//! Private SQLite transcript store, opened only when memory is enabled.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::config::AgentPaths;

const SCHEMA: &str = "CREATE TABLE exchanges (\
    id INTEGER PRIMARY KEY, \
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), \
    user_message TEXT NOT NULL, \
    final_answer TEXT NOT NULL, \
    tool_backed INTEGER NOT NULL CHECK (tool_backed IN (0, 1))\
)";
const MAX_EXCHANGES: i64 = 500;
const MAX_PROMPT_BYTES: usize = 4096;
const MAX_ANSWER_BYTES: usize = 32 * 1024;

pub(crate) struct MemoryStore {
    connection: Connection,
}

pub(crate) struct StoredExchange {
    pub(crate) user_message: String,
    pub(crate) final_answer: String,
    pub(crate) tool_backed: bool,
}

impl MemoryStore {
    /// Open only an existing private parent. Tests supply an isolated directory.
    pub(crate) fn open_at(path: &Path) -> io::Result<Self> {
        let parent = path
            .parent()
            .ok_or_else(|| invalid("Database parent is missing"))?;
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(invalid("Database path must be an absolute file path"));
        }
        check_dir(parent, true)?;
        if fs::canonicalize(parent)? != parent {
            return Err(invalid(
                "Database parent contains a symlink or noncanonical path",
            ));
        }

        // SQLite uses a rollback journal by default. Inspect any leftovers before opening.
        for suffix in ["-journal", "-wal", "-shm"] {
            let mut name = path.as_os_str().to_os_string();
            name.push(suffix);
            if let Some(meta) = optional_metadata(Path::new(&name))? {
                check_private_file(&meta)?;
                if suffix != "-journal" {
                    return Err(invalid("Unexpected SQLite WAL sidecar"));
                }
            }
        }

        match optional_metadata(path)? {
            Some(meta) => check_private_file(&meta)?,
            None => {
                // Pre-create with O_EXCL and O_NOFOLLOW so SQLite never creates a public DB.
                match OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(path)
                {
                    Ok(_) => (),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        check_private_file(&fs::symlink_metadata(path)?)?
                    }
                    Err(error) => return Err(error),
                }
            }
        }

        let mut connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(db_error)?;
        check_private_file(&fs::symlink_metadata(path)?)?;
        let integrity: String = connection
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(db_error)?;
        if integrity != "ok" {
            return Err(invalid("Database integrity check failed"));
        }
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(db_error)?;
        match version {
            0 => {
                let object_count: i64 = connection
                    .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
                    .map_err(db_error)?;
                if object_count != 0 {
                    return Err(invalid("Unversioned database is not empty"));
                }
                let transaction = connection.transaction().map_err(db_error)?;
                transaction.execute_batch(SCHEMA).map_err(db_error)?;
                transaction
                    .execute_batch("PRAGMA user_version = 1")
                    .map_err(db_error)?;
                transaction.commit().map_err(db_error)?;
            }
            1 => {
                let actual: Option<String> = connection
                    .query_row(
                        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'exchanges'",
                        [],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(db_error)?;
                if actual.as_deref() != Some(SCHEMA) {
                    return Err(invalid("Unsupported version 1 database schema"));
                }
            }
            _ => return Err(invalid("Unsupported database schema version")),
        }

        Ok(Self { connection })
    }

    /// Called at daemon startup only when memory is explicitly enabled.
    pub(crate) fn open_for_paths(paths: &AgentPaths) -> io::Result<Self> {
        let parent = paths
            .memory_dir()
            .parent()
            .ok_or_else(|| invalid("Agent home parent is missing"))?;
        check_dir(parent, false)?;
        if fs::canonicalize(parent)? != parent {
            return Err(invalid(
                "Agent home parent contains a symlink or noncanonical path",
            ));
        }
        match optional_metadata(paths.memory_dir())? {
            Some(_) => check_dir(paths.memory_dir(), true)?,
            None => {
                fs::DirBuilder::new()
                    .mode(0o700)
                    .create(paths.memory_dir())?;
                check_dir(paths.memory_dir(), true)?;
            }
        }
        Self::open_at(paths.memory_db())
    }

    pub(crate) fn save_exchange(
        &mut self,
        prompt: &str,
        final_answer: &str,
        tool_backed: bool,
    ) -> io::Result<()> {
        if prompt.trim().is_empty()
            || final_answer.trim().is_empty()
            || prompt.len() > MAX_PROMPT_BYTES
            || final_answer.len() > MAX_ANSWER_BYTES
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Completed exchange is empty or exceeds the memory size limit",
            ));
        }
        let transaction = self.connection.transaction().map_err(db_error)?;
        transaction
            .execute(
                "INSERT INTO exchanges (user_message, final_answer, tool_backed) VALUES (?1, ?2, ?3)",
                params![prompt, final_answer, i64::from(tool_backed)],
            )
            .map_err(db_error)?;
        transaction
            .execute(
                "DELETE FROM exchanges WHERE id NOT IN (SELECT id FROM exchanges ORDER BY id DESC LIMIT ?1)",
                [MAX_EXCHANGES],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        Ok(())
    }

    /// Return at most five complete pairs in chronological ID order.
    pub(crate) fn recent_exchanges(&self) -> io::Result<Vec<StoredExchange>> {
        let mut statement = self
            .connection
            .prepare("SELECT user_message, final_answer, tool_backed FROM exchanges ORDER BY id DESC LIMIT 5")
            .map_err(db_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(db_error)?;
        let mut exchanges = Vec::new();
        for row in rows {
            let (user_message, final_answer, tool_backed) = row.map_err(db_error)?;
            if user_message.trim().is_empty() || final_answer.trim().is_empty() {
                return Err(invalid("Stored exchange is incomplete"));
            }
            let tool_backed = match tool_backed {
                0 => false,
                1 => true,
                _ => return Err(invalid("Stored exchange has an invalid tool marker")),
            };
            exchanges.push(StoredExchange {
                user_message,
                final_answer,
                tool_backed,
            });
        }
        exchanges.reverse();
        Ok(exchanges)
    }
}

fn optional_metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn check_owner(meta: &fs::Metadata) -> io::Result<()> {
    if meta.uid() != unsafe { libc::geteuid() } {
        return Err(invalid("Memory path belongs to another user"));
    }
    Ok(())
}

fn check_dir(path: &Path, private: bool) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_dir() {
        return Err(invalid("Memory directory is not a real directory"));
    }
    check_owner(&meta)?;
    if private && meta.mode() & 0o777 != 0o700 {
        return Err(invalid("Memory directory must have mode 0700"));
    }
    if !private && meta.mode() & 0o022 != 0 {
        return Err(invalid("Agent home parent is writable by other users"));
    }
    Ok(())
}

fn check_private_file(meta: &fs::Metadata) -> io::Result<()> {
    if !meta.file_type().is_file() {
        return Err(invalid("Database or sidecar is not a regular file"));
    }
    check_owner(meta)?;
    if meta.mode() & 0o777 != 0o600 {
        return Err(invalid("Database or sidecar must have mode 0600"));
    }
    Ok(())
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn db_error(error: rusqlite::Error) -> io::Error {
    io::Error::other(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn private_dir() -> tempfile::TempDir {
        let dir = tempfile::Builder::new()
            .prefix("dope-memory-")
            .tempdir()
            .unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    #[test]
    fn creates_and_reopens_private_versioned_exchange_store() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let store = MemoryStore::open_at(&path).unwrap();
        let version: i64 = store
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
        assert_eq!(fs::metadata(dir.path()).unwrap().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(&path).unwrap().uid(), unsafe {
            libc::geteuid()
        });
        store.connection.execute("INSERT INTO exchanges (user_message, final_answer, tool_backed) VALUES (?1, ?2, ?3)", ("complete user", "final answer", 1)).unwrap();
        drop(store);
        let reopened = MemoryStore::open_at(&path).unwrap();
        let row: (i64, String, String, String, i64) = reopened.connection.query_row("SELECT id, created_at, user_message, final_answer, tool_backed FROM exchanges ORDER BY id", [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))).unwrap();
        assert_eq!(row.0, 1);
        assert!(!row.1.is_empty());
        assert_eq!(
            (row.2.as_str(), row.3.as_str(), row.4),
            ("complete user", "final answer", 1)
        );
        assert!(reopened.connection.execute("INSERT INTO exchanges (user_message, final_answer, tool_backed) VALUES ('u', 'a', 2)", []).is_err());
    }

    #[test]
    fn rejects_missing_parent_and_unsafe_file_types() {
        let dir = private_dir();
        assert!(MemoryStore::open_at(&dir.path().join("missing/memory.db")).is_err());
        let target = dir.path().join("target");
        fs::write(&target, "contents").unwrap();
        std::os::unix::fs::symlink(&target, dir.path().join("memory.db")).unwrap();
        assert!(MemoryStore::open_at(&dir.path().join("memory.db")).is_err());
        fs::remove_file(dir.path().join("memory.db")).unwrap();
        fs::create_dir(dir.path().join("memory.db")).unwrap();
        assert!(MemoryStore::open_at(&dir.path().join("memory.db")).is_err());
    }

    #[test]
    fn rejects_corrupt_unknown_version_and_unversioned_data() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        fs::write(&path, "not sqlite").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(MemoryStore::open_at(&path).is_err());
        fs::remove_file(&path).unwrap();
        let store = MemoryStore::open_at(&path).unwrap();
        store
            .connection
            .execute_batch("PRAGMA user_version = 2")
            .unwrap();
        drop(store);
        assert!(MemoryStore::open_at(&path).is_err());

        let other = dir.path().join("other.db");
        let connection = Connection::open(&other).unwrap();
        connection
            .execute_batch("CREATE TABLE unrelated (id INTEGER)")
            .unwrap();
        drop(connection);
        fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(MemoryStore::open_at(&other).is_err());
    }

    #[test]
    fn rejects_unsafe_modes_and_noncanonical_parent() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let store = MemoryStore::open_at(&path).unwrap();
        drop(store);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(MemoryStore::open_at(&path).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let alias = dir.path().with_extension("alias");
        std::os::unix::fs::symlink(dir.path(), &alias).unwrap();
        assert!(MemoryStore::open_at(&alias.join("memory.db")).is_err());
        fs::remove_file(alias).unwrap();
    }

    #[test]
    fn rollback_journal_is_private_and_wal_sidecars_are_rejected() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut store = MemoryStore::open_at(&path).unwrap();
        let transaction = store.connection.transaction().unwrap();
        transaction.execute("INSERT INTO exchanges (user_message, final_answer, tool_backed) VALUES ('u', 'a', 0)", []).unwrap();
        let journal = dir.path().join("memory.db-journal");
        assert_eq!(fs::metadata(&journal).unwrap().mode() & 0o777, 0o600);
        transaction.rollback().unwrap();
        drop(store);

        let wal = dir.path().join("memory.db-wal");
        fs::write(&wal, "unexpected").unwrap();
        fs::set_permissions(&wal, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(MemoryStore::open_at(&path).is_err());
    }

    #[test]
    fn saves_complete_pairs_and_prunes_oldest_pairs() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut store = MemoryStore::open_at(&path).unwrap();
        store.save_exchange("first", "final", false).unwrap();
        for n in 1..=MAX_EXCHANGES {
            store
                .save_exchange(&format!("user {n}"), "answer", true)
                .unwrap();
        }
        drop(store);
        let reopened = MemoryStore::open_at(&path).unwrap();
        let (count, first_id, last_id): (i64, i64, i64) = reopened
            .connection
            .query_row(
                "SELECT count(*), min(id), max(id) FROM exchanges",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((count, first_id, last_id), (MAX_EXCHANGES, 2, 501));
        let last: (String, String, i64) = reopened
            .connection
            .query_row(
                "SELECT user_message, final_answer, tool_backed FROM exchanges WHERE id = ?1",
                [last_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(last, ("user 500".into(), "answer".into(), 1));
    }

    #[test]
    fn retention_failure_rolls_back_the_new_pair() {
        let dir = private_dir();
        let mut store = MemoryStore::open_at(&dir.path().join("memory.db")).unwrap();
        store
            .connection
            .execute_batch(&format!(
                "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < {MAX_EXCHANGES}) \
                 INSERT INTO exchanges (user_message, final_answer, tool_backed) SELECT 'old', 'answer', 0 FROM n; \
                 CREATE TRIGGER block_retention BEFORE DELETE ON exchanges BEGIN SELECT RAISE(ABORT, 'retention failure'); END;"
            ))
            .unwrap();
        let error = store.save_exchange("new", "answer", false).unwrap_err();
        assert!(error.to_string().contains("retention failure"));
        let (count, new_count): (i64, i64) = store
            .connection
            .query_row(
                "SELECT count(*), sum(user_message = 'new') FROM exchanges",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((count, new_count), (MAX_EXCHANGES, 0));
    }

    #[test]
    fn rejects_oversized_exchange_without_truncation() {
        let dir = private_dir();
        let mut store = MemoryStore::open_at(&dir.path().join("memory.db")).unwrap();
        assert!(
            store
                .save_exchange("prompt", &"a".repeat(MAX_ANSWER_BYTES + 1), false)
                .is_err()
        );
        let count: i64 = store
            .connection
            .query_row("SELECT count(*) FROM exchanges", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}

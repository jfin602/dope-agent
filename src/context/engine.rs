//! The versioned SQLite authority for completed context documents.
//!
//! Stack 1 initially records validated exchanges. Later document kinds can use
//! the same connection and identity space without adding another history store.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};

use crate::config::AgentPaths;

const VERSION: i64 = 5;
const SCHEMA: &str = "CREATE TABLE documents (\
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    kind TEXT NOT NULL, \
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), \
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), \
    scope TEXT NOT NULL, \
    source TEXT NOT NULL, \
    revision INTEGER NOT NULL CHECK (revision > 0), \
    lifecycle TEXT NOT NULL, \
    tool_backed INTEGER NOT NULL CHECK (tool_backed IN (0, 1)), \
    payload TEXT NOT NULL CHECK (json_valid(payload) AND length(CAST(payload AS BLOB)) <= 40960)\
)";
const INDEX: &str = "CREATE INDEX documents_scope_id ON documents(scope, id)";
const MAX_REQUEST_BYTES: usize = 4096;
const MAX_ANSWER_BYTES: usize = 32 * 1024;
const MAX_PAYLOAD_BYTES: usize = 40 * 1024;
const MAX_DOCUMENTS: i64 = 500;
const MAX_RECENT: i64 = 16;

/// V1 IDs are never imported. AUTOINCREMENT also prevents reuse after deletion.
pub(crate) struct ContextEngine {
    connection: Connection,
    path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExchangePayload {
    version: u8,
    request: String,
    answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExchangeDocument {
    pub(crate) id: i64,
    pub(crate) created_at: String,
    pub(crate) request: String,
    pub(crate) answer: String,
    pub(crate) tool_backed: bool,
}

impl ContextEngine {
    /// Make a disposable engine with the same schema and validation as disk mode.
    pub(crate) fn transient() -> io::Result<Self> {
        let mut connection = Connection::open_in_memory().map_err(db_error)?;
        check_capabilities(&connection)?;
        create_schema(&mut connection)?;
        Ok(Self {
            connection,
            path: None,
        })
    }

    /// Open a private on-disk engine; never interprets an older file as context.
    pub(crate) fn open_for_paths(paths: &AgentPaths) -> io::Result<Self> {
        let parent = paths
            .memory_dir()
            .parent()
            .ok_or_else(|| invalid("Agent home parent is missing"))?;
        check_dir(parent, false)?;
        if fs::canonicalize(parent)? != parent {
            return Err(invalid("Agent home parent is not canonical"));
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

    pub(crate) fn open_at(path: &Path) -> io::Result<Self> {
        Self::open_inner(path, true)
    }

    /// Inspection never creates a home or initializes an empty database.
    #[cfg(test)]
    pub(crate) fn open_existing_at(path: &Path) -> io::Result<Self> {
        Self::open_inner(path, false)
    }

    fn open_inner(path: &Path, create: bool) -> io::Result<Self> {
        let parent = path
            .parent()
            .ok_or_else(|| invalid("Database parent is missing"))?;
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(invalid("Database path must be absolute"));
        }
        check_dir(parent, true)?;
        if fs::canonicalize(parent)? != parent {
            return Err(invalid("Database parent contains a symlink"));
        }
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

        let existed = match optional_metadata(path)? {
            Some(meta) => {
                check_private_file(&meta)?;
                true
            }
            None if !create => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "No context database exists",
                ));
            }
            None => false,
        };

        if existed {
            // Classify the file with a read-only connection before any schema write.
            let readonly = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(db_error)?;
            validate_existing(&readonly)?;
        } else {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(path)?;
        }

        let mut connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(db_error)?;
        check_private_file(&fs::symlink_metadata(path)?)?;
        check_capabilities(&connection)?;
        if existed {
            validate_existing(&connection)?;
        } else {
            create_schema(&mut connection)?;
        }
        Ok(Self {
            connection,
            path: Some(path.to_path_buf()),
        })
    }

    fn ensure_private(&self) -> io::Result<()> {
        if let Some(path) = &self.path {
            check_dir(
                path.parent()
                    .ok_or_else(|| invalid("Database parent is missing"))?,
                true,
            )?;
            check_private_file(&fs::symlink_metadata(path)?)?;
        }
        Ok(())
    }

    /// Atomically insert one verified answer and enforce bounded retention.
    pub(crate) fn commit_exchange(
        &mut self,
        request: &str,
        answer: &str,
        tool_backed: bool,
    ) -> io::Result<i64> {
        self.ensure_private()?;
        let payload = ExchangePayload::new(request, answer)?;
        let encoded = serde_json::to_string(&payload).map_err(io::Error::other)?;
        if encoded.len() > MAX_PAYLOAD_BYTES {
            return Err(input("Exchange payload exceeds the document limit"));
        }
        let transaction = self.connection.transaction().map_err(db_error)?;
        transaction.execute(
            "INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange', 'normal', 'user_turn', 1, 'active', ?1, ?2)",
            params![i64::from(tool_backed), encoded],
        ).map_err(db_error)?;
        let id = transaction.last_insert_rowid();
        transaction.execute(
            "DELETE FROM documents WHERE id IN (SELECT id FROM documents WHERE kind = 'exchange' ORDER BY id DESC LIMIT -1 OFFSET ?1)",
            [MAX_DOCUMENTS],
        ).map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        Ok(id)
    }

    /// A bounded copy is safe to use after dropping the engine mutex.
    pub(crate) fn recent_exchanges(&self) -> io::Result<Vec<ExchangeDocument>> {
        self.ensure_private()?;
        let mut statement = self.connection.prepare(
            "SELECT id, created_at, tool_backed, payload FROM documents WHERE kind = 'exchange' AND scope = 'normal' AND lifecycle = 'active' ORDER BY id DESC LIMIT ?1"
        ).map_err(db_error)?;
        let rows = statement
            .query_map([MAX_RECENT], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(db_error)?;
        let mut documents = Vec::new();
        for row in rows {
            let (id, created_at, tool_backed, encoded) = row.map_err(db_error)?;
            documents.push(parse_exchange(id, created_at, tool_backed, &encoded)?);
        }
        documents.reverse();
        Ok(documents)
    }

    pub(crate) fn list_page(
        &self,
        before_id: Option<i64>,
    ) -> io::Result<(Vec<ExchangeDocument>, Option<i64>)> {
        self.ensure_private()?;
        if before_id.is_some_and(|id| id <= 0) {
            return Err(input("Document cursor must be positive"));
        }
        let mut statement = self.connection.prepare(
            "SELECT id, created_at, tool_backed, payload FROM documents WHERE kind = 'exchange' AND (?1 IS NULL OR id < ?1) ORDER BY id DESC LIMIT 11"
        ).map_err(db_error)?;
        let rows = statement
            .query_map([before_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(db_error)?;
        let mut documents = Vec::new();
        for row in rows {
            let (id, created_at, tool_backed, encoded) = row.map_err(db_error)?;
            documents.push(parse_exchange(id, created_at, tool_backed, &encoded)?);
        }
        let next = (documents.len() > 10).then(|| documents[9].id);
        documents.truncate(10);
        Ok((documents, next))
    }

    /// Forgetting has no separate projection to invalidate: the next snapshot reads this table.
    pub(crate) fn forget(&mut self, id: i64) -> io::Result<()> {
        self.ensure_private()?;
        if id <= 0 {
            return Err(input("Document ID must be positive"));
        }
        let transaction = self.connection.transaction().map_err(db_error)?;
        let removed = transaction
            .execute(
                "DELETE FROM documents WHERE id = ?1 AND kind = 'exchange'",
                [id],
            )
            .map_err(db_error)?;
        if removed == 0 {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Context document not found",
            ));
        }
        transaction.commit().map_err(db_error)
    }
}

impl ExchangePayload {
    fn new(request: &str, answer: &str) -> io::Result<Self> {
        if request.trim().is_empty()
            || answer.trim().is_empty()
            || request.len() > MAX_REQUEST_BYTES
            || answer.len() > MAX_ANSWER_BYTES
        {
            return Err(input(
                "Completed exchange is empty or exceeds its size limit",
            ));
        }
        Ok(Self {
            version: 1,
            request: request.into(),
            answer: answer.into(),
        })
    }
}

fn parse_exchange(
    id: i64,
    created_at: String,
    tool_backed: i64,
    encoded: &str,
) -> io::Result<ExchangeDocument> {
    let payload: ExchangePayload =
        serde_json::from_str(encoded).map_err(|_| invalid("Invalid exchange payload"))?;
    if payload.version != 1
        || ExchangePayload::new(&payload.request, &payload.answer).is_err()
        || id <= 0
        || created_at.is_empty()
        || !matches!(tool_backed, 0 | 1)
    {
        return Err(invalid("Invalid exchange document"));
    }
    Ok(ExchangeDocument {
        id,
        created_at,
        request: payload.request,
        answer: payload.answer,
        tool_backed: tool_backed == 1,
    })
}

fn create_schema(connection: &mut Connection) -> io::Result<()> {
    let transaction = connection.transaction().map_err(db_error)?;
    let count: i64 = transaction
        .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
        .map_err(db_error)?;
    if count != 0 {
        return Err(invalid("Unversioned database is not empty"));
    }
    transaction.execute_batch(SCHEMA).map_err(db_error)?;
    transaction.execute_batch(INDEX).map_err(db_error)?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {VERSION}"))
        .map_err(db_error)?;
    transaction.commit().map_err(db_error)
}

fn validate_existing(connection: &Connection) -> io::Result<()> {
    let integrity: String = connection
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(db_error)?;
    if integrity != "ok" {
        return Err(invalid("Database integrity check failed"));
    }
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db_error)?;
    if version == 1 {
        return Err(invalid("Legacy v1 database requires explicit retirement"));
    }
    if version != VERSION {
        return Err(invalid("Unsupported context database version"));
    }
    let mut statement = connection.prepare("SELECT type, name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY name").map_err(db_error)?;
    let objects = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(db_error)?;
    let objects = objects.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
    if objects
        != vec![
            ("table".into(), "documents".into(), SCHEMA.into()),
            ("index".into(), "documents_scope_id".into(), INDEX.into()),
        ]
    {
        return Err(invalid("Unexpected context database schema"));
    }
    // A valid schema can still contain malformed rows written by an older or
    // external process. Reject them before accepting the file as an authority.
    let mut rows = connection
        .prepare("SELECT id, kind, scope, source, revision, lifecycle, created_at, tool_backed, payload FROM documents")
        .map_err(db_error)?;
    let records = rows
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, String>(8)?,
            ))
        })
        .map_err(db_error)?;
    for record in records {
        let (id, kind, scope, source, revision, lifecycle, created_at, tool_backed, payload) =
            record.map_err(db_error)?;
        if kind != "exchange"
            || scope != "normal"
            || source != "user_turn"
            || revision != 1
            || lifecycle != "active"
        {
            return Err(invalid("Unsupported context document metadata"));
        }
        parse_exchange(id, created_at, tool_backed, &payload)?;
    }
    Ok(())
}

fn check_capabilities(connection: &Connection) -> io::Result<()> {
    let json: i64 = connection
        .query_row("SELECT json_valid('{}')", [], |row| row.get(0))
        .map_err(db_error)?;
    let fts: i64 = connection
        .query_row(
            "SELECT sqlite_compileoption_used('ENABLE_FTS5')",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    if json != 1 || fts != 1 {
        return Err(invalid("Bundled SQLite lacks JSON or FTS5"));
    }
    Ok(())
}

fn optional_metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn check_dir(path: &Path, private: bool) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_dir() || meta.uid() != unsafe { libc::geteuid() } {
        return Err(invalid(
            "Context directory must be a real directory owned by this user",
        ));
    }
    if private && meta.mode() & 0o777 != 0o700 {
        return Err(invalid("Context directory must have mode 0700"));
    }
    if !private && meta.mode() & 0o022 != 0 {
        return Err(invalid("Context parent is writable by other users"));
    }
    Ok(())
}

fn check_private_file(meta: &fs::Metadata) -> io::Result<()> {
    if !meta.file_type().is_file()
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o777 != 0o600
    {
        return Err(invalid(
            "Context database or sidecar must be a private regular file",
        ));
    }
    Ok(())
}

fn input(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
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
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    #[test]
    fn fresh_store_reopens_with_stable_nonreused_ids() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        assert_eq!(engine.commit_exchange("first", "one", false).unwrap(), 1);
        assert_eq!(engine.commit_exchange("second", "two", true).unwrap(), 2);
        engine.forget(2).unwrap();
        drop(engine);
        let mut engine = ContextEngine::open_at(&path).unwrap();
        assert_eq!(engine.commit_exchange("third", "three", false).unwrap(), 3);
        assert_eq!(
            engine
                .recent_exchanges()
                .unwrap()
                .iter()
                .map(|d| d.id)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        let version: i64 = engine
            .connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
    }

    #[test]
    fn payload_limits_and_invalid_rows_are_rejected() {
        let mut engine = ContextEngine::transient().unwrap();
        engine
            .commit_exchange(
                &"u".repeat(MAX_REQUEST_BYTES),
                &"a".repeat(MAX_ANSWER_BYTES),
                false,
            )
            .unwrap();
        assert!(
            engine
                .commit_exchange(&"u".repeat(MAX_REQUEST_BYTES + 1), "a", false)
                .is_err()
        );
        assert!(
            engine
                .commit_exchange("u", &"a".repeat(MAX_ANSWER_BYTES + 1), false)
                .is_err()
        );
        assert!(engine.connection.execute("INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange','normal','user_turn',1,'active',0,'not json')", []).is_err());
        engine.connection.execute("INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange','normal','user_turn',1,'active',0,'{}')", []).unwrap();
        assert!(engine.recent_exchanges().is_err());
    }

    #[test]
    fn legacy_and_unknown_files_are_unchanged() {
        let dir = private_dir();
        for version in [0, 1, 9] {
            let path = dir.path().join(format!("{version}.db"));
            let db = Connection::open(&path).unwrap();
            db.execute_batch(&format!("CREATE TABLE exchanges (value TEXT); INSERT INTO exchanges VALUES ('kept'); PRAGMA user_version = {version}")).unwrap();
            drop(db);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            let before = fs::read(&path).unwrap();
            assert!(ContextEngine::open_at(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), before);
        }
    }

    #[test]
    fn failed_retention_rolls_back_insert() {
        let mut engine = ContextEngine::transient().unwrap();
        engine.commit_exchange("old", "answer", false).unwrap();
        engine.connection.execute_batch("CREATE TRIGGER fail_delete BEFORE DELETE ON documents BEGIN SELECT RAISE(ABORT, 'blocked'); END").unwrap();
        for _ in 1..MAX_DOCUMENTS {
            engine.commit_exchange("old", "answer", false).unwrap();
        }
        assert!(engine.commit_exchange("new", "answer", false).is_err());
        let count: i64 = engine
            .connection
            .query_row("SELECT count(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, MAX_DOCUMENTS);
    }

    #[test]
    fn rejects_unsafe_corrupt_and_unexpected_schema() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        fs::write(&path, "corrupt").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(ContextEngine::open_at(&path).is_err());
        fs::remove_file(&path).unwrap();
        let engine = ContextEngine::open_at(&path).unwrap();
        engine
            .connection
            .execute_batch("CREATE TABLE unexpected (x INTEGER)")
            .unwrap();
        drop(engine);
        assert!(ContextEngine::open_at(&path).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(ContextEngine::open_at(&path).is_err());
    }

    #[test]
    fn rejects_invalid_existing_document_and_symlink() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let engine = ContextEngine::open_at(&path).unwrap();
        engine.connection.execute("INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange','normal','user_turn',1,'active',0,'{}')", []).unwrap();
        drop(engine);
        let before = fs::read(&path).unwrap();
        assert!(ContextEngine::open_at(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        let alias = dir.path().join("alias.db");
        std::os::unix::fs::symlink(&path, &alias).unwrap();
        assert!(ContextEngine::open_at(&alias).is_err());
    }

    #[test]
    fn failed_schema_creation_leaves_transaction_uncommitted() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch("CREATE TABLE unrelated (id INTEGER)")
            .unwrap();
        assert!(create_schema(&mut connection).is_err());
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 0);
        let documents: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'documents'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(documents, 0);
    }
}

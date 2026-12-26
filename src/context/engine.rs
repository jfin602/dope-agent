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

const VERSION: i64 = 6;
const PREVIOUS_VERSION: i64 = 5;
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
const EXPIRY_COLUMN: &str = "ALTER TABLE documents ADD COLUMN expires_at TEXT";
const FTS_SCHEMA: &str =
    "CREATE VIRTUAL TABLE document_fts USING fts5(request_text, tokenize='unicode61')";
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
            // Recheck after opening writable; the earlier read-only check must
            // never be the sole basis for changing an existing file.
            validate_existing(&connection)?;
            match database_version(&connection)? {
                PREVIOUS_VERSION => upgrade_v5(&mut connection)?,
                VERSION => {
                    if validate_v6_index(&connection).is_err() {
                        // The primary records were validated read-only above. A derived
                        // index can be rebuilt without changing their identity or bytes.
                        rebuild_fts(&mut connection)?;
                        validate_v6_index(&connection)?;
                    }
                }
                _ => return Err(invalid("Unsupported context database version")),
            }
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
        transaction
            .execute(
                "INSERT INTO document_fts(rowid, request_text) VALUES (?1, ?2)",
                params![id, request],
            )
            .map_err(db_error)?;
        transaction.execute(
            "DELETE FROM document_fts WHERE rowid IN (SELECT id FROM documents WHERE kind = 'exchange' ORDER BY id DESC LIMIT -1 OFFSET ?1)",
            [MAX_DOCUMENTS],
        ).map_err(db_error)?;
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
        transaction
            .execute("DELETE FROM document_fts WHERE rowid = ?1", [id])
            .map_err(db_error)?;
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
    transaction.execute_batch(EXPIRY_COLUMN).map_err(db_error)?;
    transaction.execute_batch(FTS_SCHEMA).map_err(db_error)?;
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
    let version = database_version(connection)?;
    if version == 1 {
        return Err(invalid("Legacy v1 database requires explicit retirement"));
    }
    if version != PREVIOUS_VERSION && version != VERSION {
        return Err(invalid("Unsupported context database version"));
    }
    if version == VERSION {
        validate_v6_schema(connection)?;
        validate_documents(connection, true)?;
        return Ok(());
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
    validate_documents(connection, false)
}

fn database_version(connection: &Connection) -> io::Result<i64> {
    connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db_error)
}

/// Validate primary records before trusting them as a source for an index rebuild.
fn validate_documents(connection: &Connection, has_expiry: bool) -> io::Result<()> {
    let expiry = if has_expiry { ", expires_at" } else { "" };
    let mut rows = connection
        .prepare(&format!("SELECT id, kind, scope, source, revision, lifecycle, created_at, updated_at, tool_backed, payload{expiry} FROM documents"))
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
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, String>(9)?,
                if has_expiry {
                    row.get::<_, Option<String>>(10)?
                } else {
                    None
                },
            ))
        })
        .map_err(db_error)?;
    for record in records {
        let (
            id,
            kind,
            scope,
            source,
            revision,
            lifecycle,
            created_at,
            updated_at,
            tool_backed,
            payload,
            expires_at,
        ) = record.map_err(db_error)?;
        if kind != "exchange"
            || scope != "normal"
            || source != "user_turn"
            || revision != 1
            || (if has_expiry {
                !matches!(lifecycle.as_str(), "active" | "superseded")
            } else {
                lifecycle != "active"
            })
            || expires_at
                .as_ref()
                .is_some_and(|expiry| expiry.len() != 24 || !expiry.ends_with('Z'))
        {
            return Err(invalid("Unsupported context document metadata"));
        }
        // Version 5 accepted any updated_at text; migration must preserve it,
        // including an empty value, rather than silently narrowing that contract.
        let _ = updated_at;
        parse_exchange(id, created_at, tool_backed, &payload)?;
    }
    Ok(())
}

/// Use the same DDL path on fresh and upgraded stores so the schema fingerprint is exact.
fn upgrade_v5(connection: &mut Connection) -> io::Result<()> {
    upgrade_v5_steps(connection, || Ok(()))
}

fn upgrade_v5_steps(
    connection: &mut Connection,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let transaction = connection.transaction().map_err(db_error)?;
    transaction.execute_batch(EXPIRY_COLUMN).map_err(db_error)?;
    transaction.execute_batch(FTS_SCHEMA).map_err(db_error)?;
    backfill_fts(&transaction)?;
    before_commit()?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {VERSION}"))
        .map_err(db_error)?;
    transaction.commit().map_err(db_error)
}

fn backfill_fts(connection: &Connection) -> io::Result<()> {
    let mut statement = connection.prepare("SELECT id, created_at, tool_backed, payload FROM documents WHERE kind = 'exchange' AND lifecycle = 'active' AND (expires_at IS NULL OR expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) ORDER BY id").map_err(db_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(db_error)?;
    for row in rows {
        let (id, created_at, tool_backed, payload) = row.map_err(db_error)?;
        let document = parse_exchange(id, created_at, tool_backed, &payload)?;
        connection
            .execute(
                "INSERT INTO document_fts(rowid, request_text) VALUES (?1, ?2)",
                params![id, document.request],
            )
            .map_err(db_error)?;
    }
    Ok(())
}

/// Rebuild only from validated primary rows, and roll back on any FTS failure.
fn rebuild_fts(connection: &mut Connection) -> io::Result<()> {
    validate_v6_schema(connection)?;
    validate_documents(connection, true)?;
    let transaction = connection.transaction().map_err(db_error)?;
    transaction
        .execute("DELETE FROM document_fts", [])
        .map_err(db_error)?;
    backfill_fts(&transaction)?;
    transaction.commit().map_err(db_error)
}

fn schema_objects(connection: &Connection) -> io::Result<Vec<(String, String, String)>> {
    let mut statement = connection.prepare("SELECT type, name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY name").map_err(db_error)?;
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)
}

fn validate_v6_schema(connection: &Connection) -> io::Result<()> {
    let mut expected = Connection::open_in_memory().map_err(db_error)?;
    create_schema(&mut expected)?;
    if schema_objects(connection)? != schema_objects(&expected)? {
        return Err(invalid("Unexpected context database schema"));
    }
    Ok(())
}

fn validate_v6_index(connection: &Connection) -> io::Result<()> {
    validate_v6_schema(connection)?;
    validate_documents(connection, true)?;
    let mut statement = connection
        .prepare("SELECT rowid, request_text FROM document_fts ORDER BY rowid")
        .map_err(db_error)?;
    let indexed = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    let mut statement = connection.prepare("SELECT id, created_at, tool_backed, payload FROM documents WHERE lifecycle = 'active' AND (expires_at IS NULL OR expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) ORDER BY id").map_err(db_error)?;
    let records = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(db_error)?;
    let mut expected = Vec::new();
    for record in records {
        let (id, created_at, tool_backed, payload) = record.map_err(db_error)?;
        expected.push((
            id,
            parse_exchange(id, created_at, tool_backed, &payload)?.request,
        ));
    }
    if indexed != expected {
        return Err(invalid("Context search index is inconsistent"));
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

    fn version_five_fixture(path: &Path) {
        let connection = Connection::open(path).unwrap();
        connection.execute_batch(SCHEMA).unwrap();
        connection.execute_batch(INDEX).unwrap();
        connection.execute_batch("PRAGMA user_version = 5").unwrap();
        let maximum_request = "x".repeat(MAX_REQUEST_BYTES);
        let rows = [
            ("Café résumé 東京", "ordinary reply", 0),
            ("another topic", "assistant only moonclaim", 1),
            ("deleted row", "gone", 0),
            (maximum_request.as_str(), "maximum request", 0),
        ];
        for (request, answer, tool_backed) in rows {
            let payload =
                serde_json::to_string(&ExchangePayload::new(request, answer).unwrap()).unwrap();
            connection.execute("INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange', 'normal', 'user_turn', 1, 'active', ?1, ?2)", params![tool_backed, payload]).unwrap();
        }
        connection
            .execute("DELETE FROM documents WHERE id = 3", [])
            .unwrap();
        connection.execute("UPDATE documents SET created_at = '2026-01-01T00:00:00.000Z', updated_at = '2026-01-02T00:00:00.000Z' WHERE id IN (1, 2)", []).unwrap();
        drop(connection);
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn primary_rows(connection: &Connection) -> Vec<String> {
        let mut statement = connection
            .prepare("SELECT json_array(id, kind, created_at, updated_at, scope, source, revision, lifecycle, tool_backed, hex(CAST(payload AS BLOB))) FROM documents ORDER BY id")
            .unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn upgrades_exact_v5_fixture_without_changing_primary_records() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        version_five_fixture(&path);
        let previous = Connection::open(&path).unwrap();
        let before = primary_rows(&previous);
        drop(previous);
        let mut engine = ContextEngine::open_at(&path).unwrap();
        assert_eq!(primary_rows(&engine.connection), before);
        assert_eq!(database_version(&engine.connection).unwrap(), VERSION);
        let search = |term: &str| -> Vec<i64> {
            let mut statement = engine
                .connection
                .prepare(
                    "SELECT rowid FROM document_fts WHERE document_fts MATCH ?1 ORDER BY rowid",
                )
                .unwrap();
            statement
                .query_map([term], |row| row.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        assert_eq!(search("café"), [1]);
        assert_eq!(search("moonclaim"), Vec::<i64>::new());
        assert_eq!(search("deleted"), Vec::<i64>::new());
        assert_eq!(engine.commit_exchange("later", "answer", false).unwrap(), 5);
        engine.forget(1).unwrap();
        drop(engine);
        let engine = ContextEngine::open_at(&path).unwrap();
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'café'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn failed_upgrade_rolls_back_and_index_rebuild_preserves_documents() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        version_five_fixture(&path);
        let before_bytes = fs::read(&path).unwrap();
        let mut connection = Connection::open(&path).unwrap();
        assert!(upgrade_v5_steps(&mut connection, || Err(io::Error::other("injected"))).is_err());
        assert_eq!(database_version(&connection).unwrap(), PREVIOUS_VERSION);
        assert_eq!(schema_objects(&connection).unwrap().len(), 2);
        drop(connection);
        assert_eq!(fs::read(&path).unwrap(), before_bytes);
        let engine = ContextEngine::open_at(&path).unwrap();
        let before = primary_rows(&engine.connection);
        engine
            .connection
            .execute("DELETE FROM document_fts WHERE rowid = 1", [])
            .unwrap();
        drop(engine);
        let repaired = ContextEngine::open_at(&path).unwrap();
        assert_eq!(primary_rows(&repaired.connection), before);
        assert_eq!(
            repaired
                .connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'café'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
    }

    #[test]
    fn retention_and_private_turns_do_not_leave_durable_search_text() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut durable = ContextEngine::open_at(&path).unwrap();
        durable
            .commit_exchange("uniqueold", "answer", false)
            .unwrap();
        for _ in 0..MAX_DOCUMENTS {
            durable.commit_exchange("routine", "answer", false).unwrap();
        }
        assert_eq!(
            durable
                .connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'uniqueold'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        assert_eq!(
            durable
                .connection
                .query_row("SELECT count(*) FROM document_fts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            MAX_DOCUMENTS
        );
        let mut private = ContextEngine::transient().unwrap();
        private
            .commit_exchange("privateonly", "answer", false)
            .unwrap();
        drop(private);
        drop(durable);
        let durable = ContextEngine::open_at(&path).unwrap();
        assert_eq!(
            durable
                .connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'privateonly'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn malformed_fts_schema_is_rejected_without_rewriting_primary_rows() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        engine.commit_exchange("kept", "answer", false).unwrap();
        let before = primary_rows(&engine.connection);
        engine
            .connection
            .execute_batch("DROP TABLE document_fts; CREATE TABLE document_fts (request_text TEXT)")
            .unwrap();
        drop(engine);
        assert!(ContextEngine::open_at(&path).is_err());
        let connection = Connection::open(&path).unwrap();
        assert_eq!(primary_rows(&connection), before);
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

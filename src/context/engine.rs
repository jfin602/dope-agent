//! The versioned SQLite authority for completed context documents.
//!
//! It owns validated exchanges, corrections, derived evidence and compact
//! sandbox outcomes. Read-only projections reuse those documents without
//! adding another history store.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io;
use std::ops::Deref;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, Savepoint, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::config::AgentPaths;

mod derived;
mod diagnostic;
mod export;
pub(crate) use export::RenderedExport;
mod project_source;
// Some owner-facing chat operations are intentionally wired by later bounds.
#[allow(dead_code)]
mod chats;
pub(crate) use chats::valid_turn_key;
pub(crate) use derived::{
    Attribution, ConsolidationSource, DerivedCandidate, DerivedKind, ObservationOrigin, ProjectFact,
};
use derived::{
    owner_derived_description, rebuild_derived_index, validate_derived, validate_derived_index,
};
pub(crate) use diagnostic::VerifiedDiagnostic;

const VERSION: i64 = 14;
const LIFECYCLE_PREVIOUS_VERSION: i64 = 13;
const TURN_KEY_PREVIOUS_VERSION: i64 = 12;
const CHAT_PREVIOUS_VERSION: i64 = 11;
const PROJECT_SOURCE_PREVIOUS_VERSION: i64 = 10;
const DIAGNOSTIC_PREVIOUS_VERSION: i64 = 9;
const MAINTENANCE_VERSION: i64 = 8;
const DERIVED_VERSION: i64 = 7;
const PREVIOUS_VERSION: i64 = 6;
const LEGACY_VERSION: i64 = 5;
const EXCHANGE_VERSION: i64 = 1;
const V1_SCHEMA: &str = "CREATE TABLE exchanges (\
    id INTEGER PRIMARY KEY, \
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), \
    user_message TEXT NOT NULL, \
    final_answer TEXT NOT NULL, \
    tool_backed INTEGER NOT NULL CHECK (tool_backed IN (0, 1))\
)";
const V8_SCHEMA: &str = "CREATE TABLE documents (\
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
    payload TEXT NOT NULL CHECK (json_valid(payload) AND length(CAST(payload AS BLOB)) <= 262144)\
)";
const INDEX: &str = "CREATE INDEX documents_scope_id ON documents(scope, id)";
const EXPIRY_COLUMN: &str = "ALTER TABLE documents ADD COLUMN expires_at TEXT";
const FTS_SCHEMA: &str =
    "CREATE VIRTUAL TABLE document_fts USING fts5(request_text, tokenize='unicode61')";
const DERIVED_SCHEMA: &str = "CREATE TABLE context_meta (id INTEGER PRIMARY KEY CHECK(id = 1), clear_cutoff INTEGER NOT NULL CHECK(clear_cutoff >= 0), generation INTEGER NOT NULL CHECK(generation >= 0));\
INSERT INTO context_meta(id, clear_cutoff, generation) VALUES (1, 0, 0);\
CREATE TABLE derived_edges (child_id INTEGER NOT NULL, parent_id INTEGER NOT NULL, parent_revision INTEGER NOT NULL CHECK(parent_revision > 0), PRIMARY KEY(child_id, parent_id));\
CREATE INDEX derived_edges_parent ON derived_edges(parent_id);\
CREATE TABLE observation_reuse (observation_id INTEGER PRIMARY KEY, grant_id TEXT NOT NULL, grant_epoch INTEGER NOT NULL CHECK(grant_epoch > 0), app_id TEXT NOT NULL, window_id INTEGER NOT NULL CHECK(window_id > 0), expires_at TEXT NOT NULL);\
CREATE VIRTUAL TABLE derived_fts USING fts5(text, tokenize='unicode61')";
/// A consumed source revision remains consumed after its generated claim is
/// forgotten. This is bounded bookkeeping in the same authoritative store.
const MAINTENANCE_SCHEMA: &str = "CREATE TABLE maintenance_sources (source_id INTEGER NOT NULL CHECK(source_id > 0), source_revision INTEGER NOT NULL CHECK(source_revision > 0), PRIMARY KEY(source_id, source_revision))";
// A chat groups existing exchange rows. Payloads and provenance stay in
// documents; ON DELETE CASCADE removes membership with an exchange or chat.
const CHAT_SCHEMA: &str = "CREATE TABLE chats (id TEXT PRIMARY KEY CHECK(length(id) = 32 AND id NOT GLOB '*[^0-9a-f]*'), title TEXT NOT NULL CHECK(length(CAST(title AS BLOB)) BETWEEN 1 AND 256), created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), archived INTEGER NOT NULL DEFAULT 0 CHECK(archived IN (0, 1)), use_saved_memory INTEGER NOT NULL DEFAULT 1 CHECK(use_saved_memory IN (0, 1)), completeness TEXT NOT NULL CHECK(completeness IN ('complete', 'legacy_unknown')));\
CREATE TABLE chat_state (id INTEGER PRIMARY KEY CHECK(id = 1), active_chat_id TEXT NOT NULL REFERENCES chats(id), epoch INTEGER NOT NULL CHECK(epoch > 0));\
CREATE TABLE chat_exchanges (exchange_id INTEGER PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE, chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE);\
CREATE INDEX chat_exchanges_chat_id ON chat_exchanges(chat_id, exchange_id)";
const TURN_KEY_SCHEMA: &str = "ALTER TABLE chat_exchanges ADD COLUMN turn_key TEXT;\
CREATE UNIQUE INDEX chat_exchanges_turn_key ON chat_exchanges(turn_key) WHERE turn_key IS NOT NULL";
/// One bounded metadata row per chat records working-context reset and any
/// acknowledged unsaved gap. It contains no dialogue or copied answer text.
const CHAT_LIFECYCLE_SCHEMA: &str = "CREATE TABLE chat_lifecycle (chat_id TEXT PRIMARY KEY REFERENCES chats(id) ON DELETE CASCADE, working_cutoff INTEGER NOT NULL DEFAULT 0 CHECK(working_cutoff >= 0), gap_count INTEGER NOT NULL DEFAULT 0 CHECK(gap_count >= 0));\
INSERT INTO chat_lifecycle(chat_id) SELECT id FROM chats";
const MAX_REQUEST_BYTES: usize = 4096;
const MAX_ANSWER_BYTES: usize = 32 * 1024;
const MAX_CORRECTION_BYTES: usize = 2048;
const MAX_PAYLOAD_BYTES: usize = 256 * 1024;
const MAX_DOCUMENTS: i64 = 500;
const MAX_CORRECTIONS: i64 = 128;
// Five hundred maximum-sized v1 text pairs can expand sixfold when JSON
// escapes control characters. Leave room for their exact migration.
const MAX_TOTAL_PAYLOAD_BYTES: i64 = 112 * 1024 * 1024;
const MAX_RECENT: i64 = 16;
const MAX_SEARCH_QUERY_BYTES: usize = 512;
const MAX_SEARCH_TERMS: usize = 8;
const MAX_SEARCH_TERM_BYTES: usize = 64;
const MAX_SEARCH_RESULTS: usize = 8;
/// Provenance remains valid through superseded ancestors, but any expired or
/// forgotten ancestor makes a descendant correction unavailable to recall.
const LINEAGE_SQL: &str = "WITH RECURSIVE lineage(id) AS (\
 SELECT id FROM documents WHERE kind = 'exchange' AND scope = 'normal' AND source = 'user_turn' \
 AND revision = 1 AND lifecycle IN ('active', 'superseded') AND (expires_at IS NULL OR \
 (strftime('%Y-%m-%dT%H:%M:%fZ', expires_at) = expires_at AND expires_at > ?1)) \
 UNION ALL SELECT c.id FROM documents c JOIN lineage l ON c.kind = 'correction' \
 AND json_extract(c.payload, '$.source_id') = l.id JOIN documents p ON p.id = l.id \
 WHERE c.revision = p.revision + 1 AND p.lifecycle = 'superseded' AND c.scope = 'normal' \
 AND c.source = 'user_correction' AND c.revision > 1 AND c.lifecycle IN ('active', 'superseded') \
 AND (c.expires_at IS NULL OR (strftime('%Y-%m-%dT%H:%M:%fZ', c.expires_at) = c.expires_at \
 AND c.expires_at > ?1))) ";

/// Standalone fixture upgrades use an ordinary transaction, preserving the
/// existing byte-for-byte rollback contract. During a multi-version open the
/// outer savepoint owns the file rollback and each step nests beneath it.
enum MigrationTransaction<'a> {
    Outer(Transaction<'a>),
    Nested(Savepoint<'a>),
}

impl<'a> MigrationTransaction<'a> {
    fn begin(connection: &'a mut Connection) -> rusqlite::Result<Self> {
        if connection.is_autocommit() {
            connection.transaction().map(Self::Outer)
        } else {
            connection.savepoint().map(Self::Nested)
        }
    }

    fn commit(self) -> rusqlite::Result<()> {
        match self {
            Self::Outer(transaction) => transaction.commit(),
            Self::Nested(savepoint) => savepoint.commit(),
        }
    }
}

impl Deref for MigrationTransaction<'_> {
    type Target = Connection;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Outer(transaction) => transaction,
            Self::Nested(savepoint) => savepoint,
        }
    }
}

/// Legacy v1 IDs are imported unchanged. AUTOINCREMENT prevents their reuse
/// after an owner deletes the highest migrated document.
pub(crate) struct ContextEngine {
    connection: Connection,
    path: Option<PathBuf>,
    /// Per-brain completed-turn capacity. The hard schema bound remains 500;
    /// a lower configured value never deletes existing rows on startup.
    transcript_turn_limit: i64,
    /// In-process mutation fence for request snapshots; never a second store.
    authority_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExchangePayload {
    version: u8,
    request: String,
    answer: String,
}

/// One explicit owner correction. `source_id` is its provenance edge; the
/// source document remains attributed and its lifecycle becomes superseded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CorrectionPayload {
    version: u8,
    source_id: i64,
    claim: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExchangeDocument {
    pub(crate) id: i64,
    pub(crate) created_at: String,
    pub(crate) request: String,
    pub(crate) answer: String,
    pub(crate) tool_backed: bool,
}

/// A copied user-authored statement, not an instruction or permission grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecallEvidence {
    pub(crate) id: i64,
    pub(crate) revision: i64,
    pub(crate) created_at: String,
    pub(crate) request: String,
    pub(crate) tool_backed: bool,
    pub(crate) source: &'static str,
    pub(crate) source_id: Option<i64>,
    pub(crate) source_revision: Option<i64>,
    /// Every immediate parent and the revision selected when this item was written.
    pub(crate) sources: Vec<(i64, i64)>,
    pub(crate) kind: &'static str,
    pub(crate) uncertainty: &'static str,
    pub(crate) scope: String,
    /// Human-visible relative document citation for source-backed facts.
    pub(crate) source_reference: Option<String>,
    /// An observation anywhere in the source lineage taints an Ask snapshot.
    pub(crate) screen_roots: Vec<i64>,
}

/// Bounded owner-inspection copy; no raw payload or hidden tool protocol.
pub(crate) struct MemoryDocument {
    pub(crate) id: i64,
    pub(crate) created_at: String,
    pub(crate) text: String,
    pub(crate) answer: String,
    pub(crate) tool_backed: bool,
    pub(crate) source: &'static str,
    pub(crate) source_id: Option<i64>,
    pub(crate) revision: i64,
    pub(crate) lifecycle: String,
    pub(crate) kind: String,
    pub(crate) uncertainty: String,
    pub(crate) scope: String,
    pub(crate) provenance: String,
}

/// Raw columns are copied before the owner view follows evidence edges.
struct OwnerRow {
    id: i64,
    created_at: String,
    tool_backed: i64,
    encoded: String,
    kind: String,
    revision: i64,
    lifecycle: String,
    expires_at: Option<String>,
}

/// One request-scoped view of a named activity. Its copied documents retain
/// eligible source IDs/revisions and are never stored as another authority.
pub(crate) struct ActivityProjection {
    pub(crate) exchanges: Vec<ExchangeDocument>,
    pub(crate) evidence: Vec<RecallEvidence>,
    pub(crate) relation: ActivityRelation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivityRelation {
    New,
    Continuing,
    Returning,
    Ambiguous,
}

struct ActivityNode {
    id: i64,
    revision: i64,
    lifecycle: String,
    text: String,
    source_id: Option<i64>,
}

/// The fields needed to verify one selected document and its ancestor chain.
struct RecallRow {
    id: i64,
    revision: i64,
    created_at: String,
    tool_backed: i64,
    payload: String,
    kind: String,
    scope: String,
    source: String,
    lifecycle: String,
    unexpired: bool,
}

impl ContextEngine {
    /// Startup-only policy; lower limits fail future saves without pruning
    /// historical rows. The hard ceiling keeps existing scans bounded.
    pub(crate) fn configure_transcript_turn_limit(&mut self, limit: i64) -> io::Result<()> {
        if !(10..=MAX_DOCUMENTS).contains(&limit) {
            return Err(input("Transcript turn limit must be between 10 and 500"));
        }
        self.transcript_turn_limit = limit;
        Ok(())
    }

    /// Make a disposable engine with the same schema and validation as disk mode.
    pub(crate) fn transient() -> io::Result<Self> {
        let mut connection = Connection::open_in_memory().map_err(db_error)?;
        check_capabilities(&connection)?;
        connection
            .execute_batch("PRAGMA foreign_keys = ON")
            .map_err(db_error)?;
        create_schema(&mut connection)?;
        Ok(Self {
            connection,
            path: None,
            transcript_turn_limit: MAX_DOCUMENTS,
            authority_epoch: 0,
        })
    }

    /// Open the private on-disk engine, upgrading a recognized older schema
    /// transactionally before any request can use its documents.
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
    pub(crate) fn open_existing_at(path: &Path) -> io::Result<Self> {
        Self::open_inner(path, false)
    }

    /// Validate a registered project's current database without migrating or
    /// repairing it. Listing projects must remain a read-only operation.
    pub(crate) fn check_current_at(path: &Path) -> io::Result<()> {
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
        check_private_file(&fs::symlink_metadata(path)?)?;
        let readonly = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(db_error)?;
        check_capabilities(&readonly)?;
        if !matches!(
            database_version(&readonly)?,
            VERSION
                | LIFECYCLE_PREVIOUS_VERSION
                | TURN_KEY_PREVIOUS_VERSION
                | CHAT_PREVIOUS_VERSION
                | PROJECT_SOURCE_PREVIOUS_VERSION
                | DIAGNOSTIC_PREVIOUS_VERSION
        ) {
            return Err(invalid("Project brain needs a controlled schema upgrade"));
        }
        validate_existing(&readonly)?;
        validate_v9_index(&readonly)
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
        connection
            .execute_batch("PRAGMA foreign_keys = ON")
            .map_err(db_error)?;
        check_private_file(&fs::symlink_metadata(path)?)?;
        check_capabilities(&connection)?;
        if existed {
            // Recheck after opening writable; the earlier read-only check must
            // never be the sole basis for changing an existing file.
            validate_existing(&connection)?;
            if database_version(&connection)? == VERSION {
                if validate_v9_index(&connection).is_err() {
                    // The primary rows were validated read-only above. A derived
                    // index can be rebuilt without changing their identity.
                    rebuild_fts(&mut connection)?;
                    validate_v9_index(&connection)?;
                }
            } else {
                upgrade_to_chat_schema(&mut connection)?;
            }
        } else {
            create_schema(&mut connection)?;
        }
        Ok(Self {
            connection,
            path: Some(path.to_path_buf()),
            transcript_turn_limit: MAX_DOCUMENTS,
            authority_epoch: 0,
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

    pub(crate) fn authority_epoch(&self) -> u64 {
        self.authority_epoch
    }

    /// Canonical UTC time for an observation origin, sampled immediately after
    /// a trusted capture rather than accepted from model output.
    pub(crate) fn observation_time(&self) -> io::Result<String> {
        now_utc(&self.connection)
    }

    /// Atomically insert one verified answer. Capacity never silently evicts
    /// an older chat; callers surface a failed save beside the answer.
    pub(crate) fn commit_exchange(
        &mut self,
        request: &str,
        answer: &str,
        tool_backed: bool,
    ) -> io::Result<i64> {
        self.commit_exchange_inner(request, answer, tool_backed, None)
    }

    /// A routed turn must still own the selected chat when it reaches SQLite.
    /// Both the payload and membership commit together or neither exists.
    pub(crate) fn commit_exchange_for_chat(
        &mut self,
        request: &str,
        answer: &str,
        tool_backed: bool,
        chat_id: &str,
        chat_epoch: i64,
        turn_key: Option<&str>,
    ) -> io::Result<i64> {
        self.commit_exchange_inner(
            request,
            answer,
            tool_backed,
            Some((chat_id, chat_epoch, turn_key)),
        )
    }

    fn commit_exchange_inner(
        &mut self,
        request: &str,
        answer: &str,
        tool_backed: bool,
        expected_chat: Option<(&str, i64, Option<&str>)>,
    ) -> io::Result<i64> {
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        self.ensure_private()?;
        let payload = ExchangePayload::new(request, answer)?;
        let encoded = serde_json::to_string(&payload).map_err(io::Error::other)?;
        if encoded.len() > MAX_PAYLOAD_BYTES {
            return Err(input("Exchange payload exceeds the document limit"));
        }
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (active_chat_id, active_chat_epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if expected_chat
            .is_some_and(|(id, epoch, _)| id != active_chat_id || epoch != active_chat_epoch)
        {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Chat selection changed before exchange commit",
            ));
        }
        let turn_key = expected_chat.and_then(|(_, _, key)| key);
        if turn_key.is_some_and(|key| !chats::valid_turn_key(key)) {
            return Err(input("Invalid committed turn key"));
        }
        let retained_turns: i64 = transaction.query_row(
            "SELECT count(*) FROM documents WHERE kind = 'exchange' AND scope = 'normal' AND source = 'user_turn'",
            [], |row| row.get(0),
        ).map_err(db_error)?;
        if retained_turns >= self.transcript_turn_limit {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                format!(
                    "Transcript turn limit reached ({}); answer was not saved",
                    self.transcript_turn_limit
                ),
            ));
        }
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
        transaction
            .execute(
                "INSERT INTO chat_exchanges(exchange_id, chat_id, turn_key) VALUES (?1, ?2, ?3)",
                params![id, active_chat_id, turn_key],
            )
            .map_err(db_error)?;
        transaction.execute(
            "UPDATE chats SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = (SELECT active_chat_id FROM chat_state WHERE id = 1)",
            [],
        ).map_err(db_error)?;
        check_payload_budget(&transaction)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(id)
    }

    /// Add a direct user correction without editing the attributed source.
    /// The expected revision is an optimistic check against stale controls.
    pub(crate) fn correct(
        &mut self,
        source_id: i64,
        expected_revision: i64,
        claim: &str,
    ) -> io::Result<i64> {
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        self.ensure_private()?;
        let correction = CorrectionPayload::new(source_id, claim)?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let now = now_utc(&transaction)?;
        let mut expired = transaction.prepare("SELECT id FROM documents WHERE kind = 'correction' AND expires_at <= ?1 ORDER BY id")
            .map_err(db_error)?;
        let expired_ids = expired
            .query_map([&now], |row| row.get::<_, i64>(0))
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(expired);
        for expired_id in expired_ids {
            delete_subtree(&transaction, expired_id)?;
        }
        let correction_count: i64 = transaction
            .query_row(
                "SELECT count(*) FROM documents WHERE kind = 'correction'",
                [],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        if correction_count >= MAX_CORRECTIONS {
            return Err(input("Correction count limit reached"));
        }
        let source = transaction.query_row(
            "SELECT kind, revision, lifecycle, expires_at FROM documents WHERE id = ?1 AND scope = 'normal'",
            [source_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?, row.get::<_, Option<String>>(3)?))
        ).optional().map_err(db_error)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Correction source not found"))?;
        if source.1 != expected_revision
            || source.2 != "active"
            || !matches!(source.0.as_str(), "exchange" | "correction")
        {
            return Err(input("Correction source is stale or inactive"));
        }
        if source.3.as_ref().is_some_and(|expiry| expiry <= &now) {
            return Err(input("Correction source has expired"));
        }
        let lineage_sql =
            format!("{LINEAGE_SQL} SELECT EXISTS(SELECT 1 FROM lineage WHERE id = ?2)");
        let eligible: bool = transaction
            .query_row(&lineage_sql, params![now, source_id], |row| row.get(0))
            .map_err(db_error)?;
        if !eligible {
            return Err(input("Correction source lineage is unavailable"));
        }
        let revision = expected_revision
            .checked_add(1)
            .ok_or_else(|| input("Correction revision overflow"))?;
        let encoded = serde_json::to_string(&correction).map_err(io::Error::other)?;
        transaction.execute("UPDATE documents SET lifecycle = 'superseded', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1", [source_id]).map_err(db_error)?;
        transaction
            .execute("DELETE FROM document_fts WHERE rowid = ?1", [source_id])
            .map_err(db_error)?;
        transaction.execute(
            "INSERT INTO documents(kind, scope, source, revision, lifecycle, tool_backed, payload, expires_at) VALUES ('correction', 'normal', 'user_correction', ?1, 'active', 0, ?2, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+730 days'))",
            params![revision, encoded]
        ).map_err(db_error)?;
        let id = transaction.last_insert_rowid();
        transaction
            .execute(
                "INSERT INTO document_fts(rowid, request_text) VALUES (?1, ?2)",
                params![id, claim],
            )
            .map_err(db_error)?;
        rebuild_derived_index(&transaction)?;
        check_payload_budget(&transaction)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(id)
    }

    /// Resolve an explicit user topic against the current document authority.
    /// Superseded text may route a topic name to its correction, but only the
    /// active eligible descendant can enter the returned prompt projection.
    pub(crate) fn project_activity(
        &self,
        prompt: &str,
        include_tool_backed: bool,
    ) -> io::Result<ActivityProjection> {
        self.ensure_private()?;
        let (terms, ambiguous) = activity_terms(prompt);
        if ambiguous || terms.is_empty() {
            return Ok(ActivityProjection {
                exchanges: Vec::new(),
                evidence: Vec::new(),
                relation: if ambiguous {
                    ActivityRelation::Ambiguous
                } else {
                    ActivityRelation::New
                },
            });
        }

        // This bounded scan supplies provenance routing when a correction no
        // longer contains its source's topic word. It does not expose old text.
        let mut statement = self.connection.prepare(
            "SELECT id, revision, lifecycle, kind, json_extract(payload, '$.request'), json_extract(payload, '$.claim'), json_extract(payload, '$.source_id') FROM documents WHERE scope = 'normal' AND kind IN ('exchange', 'correction') ORDER BY id DESC LIMIT 629"
        ).map_err(db_error)?;
        let rows = statement
            .query_map([], |row| {
                let kind: String = row.get(3)?;
                Ok(ActivityNode {
                    id: row.get(0)?,
                    revision: row.get(1)?,
                    lifecycle: row.get(2)?,
                    text: if kind == "exchange" {
                        row.get(4)?
                    } else {
                        row.get(5)?
                    },
                    source_id: row.get(6)?,
                })
            })
            .map_err(db_error)?;
        let nodes = rows.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
        if nodes.len() > (MAX_DOCUMENTS + MAX_CORRECTIONS) as usize {
            return Err(invalid("Context document count exceeds activity bound"));
        }
        let by_id: HashMap<i64, &ActivityNode> = nodes.iter().map(|node| (node.id, node)).collect();
        let children: HashMap<i64, i64> = nodes
            .iter()
            .filter_map(|node| node.source_id.map(|parent| (parent, node.id)))
            .collect();

        // Indexed active results retain the P2 relevance order. The scan adds
        // only provenance routes that FTS intentionally removed at correction.
        let active = self.search_recall(&terms.join(" "), include_tool_backed)?;
        let mut candidates = Vec::<(usize, usize, i64, i64)>::new();
        for (rank, item) in active.iter().enumerate() {
            let score = activity_overlap(&item.request, &terms);
            if score > 0 {
                candidates.push((score, rank, item.id, item.revision));
            }
        }
        for node in &nodes {
            if node.lifecycle != "superseded" || activity_overlap(&node.text, &terms) == 0 {
                continue;
            }
            let mut descendant = node.id;
            // Correction chains are capped at 128 documents; a cycle or
            // missing edge is treated as unavailable rather than inferred.
            for _ in 0..MAX_CORRECTIONS {
                let Some(child) = children.get(&descendant) else {
                    break;
                };
                descendant = *child;
            }
            if let Some(current) = by_id.get(&descendant)
                && current.lifecycle == "active"
            {
                candidates.push((
                    activity_overlap(&node.text, &terms),
                    active.len(),
                    current.id,
                    current.revision,
                ));
            }
        }
        candidates.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then(left.1.cmp(&right.1))
                .then(right.2.cmp(&left.2))
        });
        let mut seen_ids = HashSet::new();
        let mut seen_text = HashSet::new();
        let mut evidence = Vec::new();
        for (_, _, id, revision) in candidates {
            if !seen_ids.insert(id) {
                continue;
            }
            let Some(current) = self.eligible_recall(id, revision, include_tool_backed)? else {
                continue;
            };
            if !seen_text.insert(current.request.to_lowercase()) {
                continue;
            }
            evidence.push(current);
            if evidence.len() == MAX_SEARCH_RESULTS {
                break;
            }
        }
        let selected: HashSet<i64> = evidence.iter().map(|item| item.id).collect();
        let recent = self.recent_exchanges()?;
        let latest_id = recent.last().map(|exchange| exchange.id);
        let exchanges = recent
            .into_iter()
            .filter(|exchange| {
                selected.contains(&exchange.id) && (include_tool_backed || !exchange.tool_backed)
            })
            .collect();
        let relation = if evidence.is_empty() {
            ActivityRelation::New
        } else if latest_id.is_some_and(|id| selected.contains(&id)) {
            ActivityRelation::Continuing
        } else {
            ActivityRelation::Returning
        };
        Ok(ActivityProjection {
            exchanges,
            evidence,
            relation,
        })
    }

    /// A bounded copy is safe to use after dropping the engine mutex.
    pub(crate) fn recent_exchanges(&self) -> io::Result<Vec<ExchangeDocument>> {
        self.ensure_private()?;
        let now = now_utc(&self.connection)?;
        let mut statement = self.connection.prepare(
            "SELECT d.id, d.created_at, d.tool_backed, d.payload FROM documents d JOIN chat_exchanges m ON m.exchange_id = d.id JOIN chat_state s ON s.active_chat_id = m.chat_id AND s.id = 1 JOIN chat_lifecycle l ON l.chat_id = m.chat_id WHERE d.kind = 'exchange' AND d.scope = 'normal' AND d.source = 'user_turn' AND d.revision = 1 AND d.lifecycle = 'active' AND d.id > (SELECT clear_cutoff FROM context_meta WHERE id = 1) AND d.id > l.working_cutoff AND (d.expires_at IS NULL OR (strftime('%Y-%m-%dT%H:%M:%fZ', d.expires_at) = d.expires_at AND d.expires_at > ?1)) ORDER BY d.id DESC LIMIT ?2"
        ).map_err(db_error)?;
        let rows = statement
            .query_map(params![now, MAX_RECENT], |row| {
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

    /// Search eligible normal-scope user text. The FTS expression and result
    /// are capped, and the store bounds the number of possible matches.
    pub(crate) fn search_recall(
        &self,
        query: &str,
        include_tool_backed: bool,
    ) -> io::Result<Vec<RecallEvidence>> {
        self.ensure_private()?;
        let Some(expression) = search_expression(query)? else {
            return Ok(Vec::new());
        };
        // Check every indexed match before ranking and taking the top eight;
        // expired high-scoring rows cannot hide an eligible lower-scoring row.
        let mut statement = self.connection.prepare(
            "SELECT d.id, d.revision, bm25(document_fts) FROM document_fts JOIN documents d ON d.id = document_fts.rowid WHERE document_fts MATCH ?1 AND d.lifecycle = 'active' AND (?2 = 1 OR d.tool_backed = 0)"
        ).map_err(db_error)?;
        let rows = statement
            .query_map(params![expression, i64::from(include_tool_backed)], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, f64>(2)?,
                ))
            })
            .map_err(db_error)?;
        let candidates = rows.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
        if candidates.len() > (MAX_DOCUMENTS + MAX_CORRECTIONS) as usize {
            return Err(invalid("Indexed recall exceeds document bound"));
        }
        let mut eligible = Vec::new();
        for (id, revision, rank) in candidates {
            if let Some(item) = self.eligible_recall(id, revision, include_tool_backed)? {
                eligible.push((rank, item));
            }
        }
        eligible.sort_by(|left, right| left.0.total_cmp(&right.0).then(right.1.id.cmp(&left.1.id)));
        Ok(eligible
            .into_iter()
            .take(MAX_SEARCH_RESULTS)
            .map(|(_, item)| item)
            .collect())
    }

    /// Recheck a candidate immediately before a snapshot uses it. A correction,
    /// expiry or forget between search and assembly makes the old copy invalid.
    pub(crate) fn eligible_recall(
        &self,
        id: i64,
        revision: i64,
        include_tool_backed: bool,
    ) -> io::Result<Option<RecallEvidence>> {
        self.ensure_private()?;
        if id <= 0 || revision <= 0 {
            return Ok(None);
        }
        let now = now_utc(&self.connection)?;
        let mut current_id = id;
        let mut child_revision = None;
        let mut target = None;
        // Follow only this source chain by primary key. The 128-correction cap
        // bounds depth, and any missing, expired or stale ancestor fails closed.
        for _ in 0..=MAX_CORRECTIONS {
            let Some(row) = load_recall_row(&self.connection, current_id, &now)? else {
                return Ok(None);
            };
            if row.scope != "normal" || !row.unexpired {
                return Ok(None);
            }
            if let Some(child) = child_revision {
                if row.revision.checked_add(1) != Some(child) || row.lifecycle != "superseded" {
                    return Ok(None);
                }
            } else if row.revision != revision
                || row.lifecycle != "active"
                || (!include_tool_backed && row.tool_backed != 0)
            {
                return Ok(None);
            }
            let parsed = parse_recall(
                row.id,
                row.revision,
                row.created_at,
                row.tool_backed,
                &row.payload,
                &row.kind,
            )?;
            if target.is_none() {
                target = Some(parsed);
            }
            if row.kind == "exchange" {
                if row.source != "user_turn" || row.revision != 1 {
                    return Ok(None);
                }
                let (active_chat, saved_memory) = self.active_chat_policy()?;
                let Some(item) = target else { return Ok(None) };
                // Raw dialogue is eligible only in its own chat. An explicit
                // correction is saved knowledge, so it may cross chats only
                // while this chat's saved-memory choice is on.
                return if (item.kind == "exchange"
                    && self.source_chat_id(row.id)?.as_deref() == Some(active_chat.as_str())
                    && row.id > self.active_working_cutoff()?)
                    || (item.kind == "correction" && saved_memory)
                {
                    Ok(Some(item))
                } else {
                    Ok(None)
                };
            }
            if row.kind != "correction" || row.source != "user_correction" {
                return Ok(None);
            }
            let correction = parse_correction(row.id, &row.payload)?;
            current_id = correction.source_id;
            child_revision = Some(row.revision);
        }
        Ok(None)
    }

    pub(crate) fn list_page(
        &self,
        before_id: Option<i64>,
    ) -> io::Result<(Vec<MemoryDocument>, Option<i64>)> {
        self.owner_page(before_id, None)
    }

    /// Owner search includes uncertain derived text for inspection even when
    /// consent is off. It never makes that text eligible for an Ask prompt.
    pub(crate) fn owner_search(&self, query: &str) -> io::Result<Vec<MemoryDocument>> {
        if query.trim().is_empty() || query.len() > MAX_SEARCH_QUERY_BYTES {
            return Err(input("Owner search query is empty or too long"));
        }
        Ok(self.owner_page(None, Some(query))?.0)
    }

    pub(crate) fn inspect_document(&self, id: i64) -> io::Result<MemoryDocument> {
        self.ensure_private()?;
        if id <= 0 {
            return Err(input("Document ID must be positive"));
        }
        let row = self.connection.query_row(
            "SELECT id, created_at, tool_backed, payload, kind, revision, lifecycle, expires_at FROM documents WHERE id = ?1",
            [id], owner_row,
        ).optional().map_err(db_error)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Context document not found"))?;
        self.owner_document(row)
    }

    /// Return only active claims with an active project-document parent. The
    /// ordinary Memory page remains the full inspection and correction view.
    pub(crate) fn project_fact_previews(&self) -> io::Result<Vec<MemoryDocument>> {
        self.ensure_private()?;
        let mut statement = self
            .connection
            .prepare(
                "SELECT d.id FROM documents d JOIN derived_edges e ON e.child_id = d.id \
             JOIN documents s ON s.id = e.parent_id WHERE d.kind = 'knowledge' \
             AND d.lifecycle = 'active' AND s.kind = 'project_source' \
             AND s.lifecycle = 'active' ORDER BY d.id DESC LIMIT 6",
            )
            .map_err(db_error)?;
        let ids = statement
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(statement);
        ids.into_iter()
            .map(|id| self.inspect_document(id))
            .collect()
    }

    fn owner_page(
        &self,
        before_id: Option<i64>,
        query: Option<&str>,
    ) -> io::Result<(Vec<MemoryDocument>, Option<i64>)> {
        self.ensure_private()?;
        if before_id.is_some_and(|id| id <= 0) {
            return Err(input("Document cursor must be positive"));
        }
        let mut statement = self.connection.prepare(
            "SELECT id, created_at, tool_backed, payload, kind, revision, lifecycle, expires_at \
             FROM documents WHERE (?1 IS NULL OR id < ?1) AND \
             (?2 IS NULL OR lifecycle = 'active') AND \
             (?2 IS NULL OR instr(lower(CASE kind \
                WHEN 'exchange' THEN json_extract(payload, '$.request') \
                WHEN 'correction' THEN json_extract(payload, '$.claim') \
                ELSE json_extract(payload, '$.text') END), lower(?2)) > 0) \
             ORDER BY id DESC LIMIT 11"
        ).map_err(db_error)?;
        let rows = statement
            .query_map(params![before_id, query], owner_row)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(statement);
        let mut documents = rows
            .into_iter()
            .map(|row| self.owner_document(row))
            .collect::<io::Result<Vec<_>>>()?;
        let next = (documents.len() > 10).then(|| documents[9].id);
        documents.truncate(10);
        Ok((documents, next))
    }

    fn owner_document(&self, row: OwnerRow) -> io::Result<MemoryDocument> {
        let now = now_utc(&self.connection)?;
        let lifecycle = if row.expires_at.as_ref().is_some_and(|expiry| expiry <= &now) {
            "expired".to_string()
        } else {
            row.lifecycle
        };
        let (text, answer, source_id, source, uncertainty, scope, provenance) = match row
            .kind
            .as_str()
        {
            "exchange" => {
                let exchange = parse_exchange(
                    row.id,
                    row.created_at.clone(),
                    row.tool_backed,
                    &row.encoded,
                )?;
                (
                    exchange.request,
                    exchange.answer,
                    None,
                    "user_turn",
                    "direct_user".into(),
                    "normal".into(),
                    "User-authored request".into(),
                )
            }
            "correction" => {
                let correction = parse_correction(row.id, &row.encoded)?;
                let source_id = correction.source_id;
                (
                    correction.claim,
                    String::new(),
                    Some(source_id),
                    "user_correction",
                    "direct_user".into(),
                    "normal".into(),
                    format!("Corrects #{source_id}"),
                )
            }
            "diagnostic" => {
                let record = diagnostic::parse(&row.encoded)?;
                let (text, provenance) = record.owner_description();
                (
                    text,
                    String::new(),
                    None,
                    "sandbox_diagnostic",
                    "verified_execution_only".into(),
                    "normal".into(),
                    provenance,
                )
            }
            "project_source" => {
                let source = project_source::parse(&row.encoded)?;
                (
                    source.relative_path.clone(),
                    String::new(),
                    None,
                    "project_document",
                    if source.forgotten {
                        "forgotten_source"
                    } else {
                        "source_metadata"
                    }
                    .into(),
                    "normal".into(),
                    format!(
                        "Source revision {} at {}; {}",
                        row.revision,
                        source.observed_at,
                        if source.forgotten {
                            "facts removed; fingerprint retained to prevent unchanged re-learning"
                        } else {
                            "source metadata only"
                        }
                    ),
                )
            }
            "observation" | "episode" | "knowledge" | "task" => {
                let (text, uncertainty, scope, provenance) =
                    owner_derived_description(&self.connection, row.id, &row.kind, &row.encoded)?;
                (
                    text,
                    String::new(),
                    None,
                    "derived",
                    uncertainty,
                    scope,
                    provenance,
                )
            }
            _ => return Err(invalid("Unknown context document kind")),
        };
        Ok(MemoryDocument {
            id: row.id,
            created_at: row.created_at,
            text,
            answer,
            tool_backed: row.tool_backed == 1,
            source,
            source_id,
            revision: row.revision,
            lifecycle,
            kind: row.kind,
            uncertainty,
            scope,
            provenance,
        })
    }

    /// Forget a source and every correction or derived record that depends on it.
    pub(crate) fn forget(&mut self, id: i64) -> io::Result<()> {
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        self.ensure_private()?;
        if id <= 0 {
            return Err(input("Document ID must be positive"));
        }
        let transaction = self.connection.transaction().map_err(db_error)?;
        let exists: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE id = ?1 AND kind IN ('exchange', 'correction', 'diagnostic', 'project_source', 'observation', 'episode', 'knowledge', 'task'))",
            [id], |row| row.get(0)).map_err(db_error)?;
        if !exists {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Context document not found",
            ));
        }
        let (kind, lifecycle): (String, String) = transaction
            .query_row(
                "SELECT kind, lifecycle FROM documents WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if kind == "project_source" && lifecycle == "active" {
            project_source::forget_lineage(&transaction, id)?;
        } else {
            delete_subtree(&transaction, id)?;
        }
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(())
    }

    /// A scoped owner action carries the revision shown in Memory. The same
    /// engine lock covers this check and the mutation, including approval lag.
    pub(crate) fn forget_if_revision(&mut self, id: i64, expected_revision: i64) -> io::Result<()> {
        let actual = self.inspect_document(id)?.revision;
        if expected_revision <= 0 || actual != expected_revision {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Memory revision changed; inspect the record again",
            ));
        }
        self.forget(id)
    }
}

/// The old version hops each use a nested savepoint. This outer savepoint
/// keeps the entire recognized-version chain atomic if the final chat copy or
/// validation fails after earlier marker changes.
fn upgrade_to_chat_schema(connection: &mut Connection) -> io::Result<()> {
    upgrade_to_chat_schema_steps(connection, || Ok(()))
}

fn upgrade_to_chat_schema_steps(
    connection: &mut Connection,
    before_release: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let original_version = database_version(connection)?;
    connection
        .execute_batch("SAVEPOINT context_upgrade")
        .map_err(db_error)?;
    let result = (|| {
        match original_version {
            EXCHANGE_VERSION => migrate_v1(connection)?,
            LEGACY_VERSION => upgrade_v5(connection)?,
            PREVIOUS_VERSION
            | DERIVED_VERSION
            | MAINTENANCE_VERSION
            | DIAGNOSTIC_PREVIOUS_VERSION
            | PROJECT_SOURCE_PREVIOUS_VERSION
            | CHAT_PREVIOUS_VERSION
            | LIFECYCLE_PREVIOUS_VERSION
            | TURN_KEY_PREVIOUS_VERSION => {}
            _ => return Err(invalid("Unsupported context database version")),
        }
        if database_version(connection)? == PREVIOUS_VERSION {
            upgrade_v6(connection)?;
        }
        if database_version(connection)? == DERIVED_VERSION {
            upgrade_v7(connection)?;
        }
        if database_version(connection)? == MAINTENANCE_VERSION {
            upgrade_v8(connection)?;
        }
        if database_version(connection)? == DIAGNOSTIC_PREVIOUS_VERSION {
            upgrade_v9(connection)?;
        }
        if database_version(connection)? == PROJECT_SOURCE_PREVIOUS_VERSION {
            upgrade_v10(connection)?;
        }
        if database_version(connection)? == CHAT_PREVIOUS_VERSION {
            upgrade_v11(connection)?;
        }
        if database_version(connection)? == TURN_KEY_PREVIOUS_VERSION {
            upgrade_v12(connection)?;
        }
        if database_version(connection)? == LIFECYCLE_PREVIOUS_VERSION {
            upgrade_v13(connection)?;
        }
        validate_existing(connection)?;
        validate_v9_index(connection)?;
        before_release()
    })();
    if let Err(error) = result {
        connection
            .execute_batch("ROLLBACK TO context_upgrade; RELEASE context_upgrade")
            .map_err(db_error)?;
        return Err(error);
    }
    connection
        .execute_batch("RELEASE context_upgrade")
        .map_err(db_error)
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

impl CorrectionPayload {
    fn new(source_id: i64, claim: &str) -> io::Result<Self> {
        if source_id <= 0 || claim.trim().is_empty() || claim.len() > MAX_CORRECTION_BYTES {
            return Err(input("Correction source or claim is invalid"));
        }
        Ok(Self {
            version: 1,
            source_id,
            claim: claim.into(),
        })
    }
}

fn parse_correction(id: i64, encoded: &str) -> io::Result<CorrectionPayload> {
    let payload: CorrectionPayload =
        serde_json::from_str(encoded).map_err(|_| invalid("Invalid correction payload"))?;
    if id <= 0
        || payload.version != 1
        || payload.source_id >= id
        || CorrectionPayload::new(payload.source_id, &payload.claim).is_err()
    {
        return Err(invalid("Invalid correction document"));
    }
    Ok(payload)
}

fn load_recall_row(connection: &Connection, id: i64, now: &str) -> io::Result<Option<RecallRow>> {
    connection.query_row(
        "SELECT id, revision, created_at, tool_backed, payload, kind, scope, source, lifecycle, \
         CASE WHEN expires_at IS NULL THEN 1 \
              WHEN strftime('%Y-%m-%dT%H:%M:%fZ', expires_at) = expires_at AND expires_at > ?2 THEN 1 \
              ELSE 0 END \
         FROM documents WHERE id = ?1",
        params![id, now],
        |row| Ok(RecallRow {
            id: row.get(0)?,
            revision: row.get(1)?,
            created_at: row.get(2)?,
            tool_backed: row.get(3)?,
            payload: row.get(4)?,
            kind: row.get(5)?,
            scope: row.get(6)?,
            source: row.get(7)?,
            lifecycle: row.get(8)?,
            unexpired: row.get::<_, i64>(9)? == 1,
        })
    ).optional().map_err(db_error)
}

fn parse_recall(
    id: i64,
    revision: i64,
    created_at: String,
    tool_backed: i64,
    encoded: &str,
    kind: &str,
) -> io::Result<RecallEvidence> {
    match kind {
        "exchange" if revision == 1 => {
            let document = parse_exchange(id, created_at, tool_backed, encoded)?;
            Ok(RecallEvidence {
                id,
                revision,
                created_at: document.created_at,
                request: document.request,
                tool_backed: document.tool_backed,
                source: "user_turn",
                source_id: None,
                source_revision: None,
                sources: Vec::new(),
                kind: "exchange",
                uncertainty: "unverified",
                scope: "normal".into(),
                source_reference: None,
                screen_roots: Vec::new(),
            })
        }
        "correction" if revision > 1 && tool_backed == 0 => {
            let correction = parse_correction(id, encoded)?;
            Ok(RecallEvidence {
                id,
                revision,
                created_at,
                request: correction.claim,
                tool_backed: false,
                source: "user_correction",
                source_id: Some(correction.source_id),
                source_revision: Some(revision - 1),
                sources: vec![(correction.source_id, revision - 1)],
                kind: "correction",
                uncertainty: "user_correction",
                scope: "normal".into(),
                source_reference: None,
                screen_roots: Vec::new(),
            })
        }
        _ => Err(invalid("Unsupported recall document")),
    }
}

/// JSON provenance edges are validated on open and created only by `correct`.
/// Recursive deletion also runs during exchange retention, avoiding orphans.
fn owner_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<OwnerRow> {
    Ok(OwnerRow {
        id: row.get(0)?,
        created_at: row.get(1)?,
        tool_backed: row.get(2)?,
        encoded: row.get(3)?,
        kind: row.get(4)?,
        revision: row.get(5)?,
        lifecycle: row.get(6)?,
        expires_at: row.get(7)?,
    })
}

fn delete_subtree(connection: &Connection, id: i64) -> io::Result<()> {
    let mut statement = connection.prepare(
        "WITH RECURSIVE descendants(id) AS (SELECT ?1 UNION SELECT d.id FROM documents d JOIN descendants p ON d.kind = 'correction' AND json_extract(d.payload, '$.source_id') = p.id UNION SELECT d.id FROM documents d JOIN descendants p ON d.kind IN ('episode', 'knowledge', 'task') AND json_extract(d.payload, '$.replaces_id') = p.id UNION SELECT e.child_id FROM derived_edges e JOIN descendants p ON e.parent_id = p.id) SELECT id FROM descendants"
    ).map_err(db_error)?;
    let ids = statement
        .query_map([id], |row| row.get::<_, i64>(0))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    drop(statement);
    for child in ids.into_iter().rev() {
        connection
            .execute(
                "DELETE FROM maintenance_sources WHERE source_id = ?1",
                [child],
            )
            .map_err(db_error)?;
        connection
            .execute("DELETE FROM derived_fts WHERE rowid = ?1", [child])
            .map_err(db_error)?;
        connection
            .execute(
                "DELETE FROM observation_reuse WHERE observation_id = ?1",
                [child],
            )
            .map_err(db_error)?;
        connection
            .execute(
                "DELETE FROM derived_edges WHERE child_id = ?1 OR parent_id = ?1",
                [child],
            )
            .map_err(db_error)?;
        connection
            .execute("DELETE FROM document_fts WHERE rowid = ?1", [child])
            .map_err(db_error)?;
        connection
            .execute("DELETE FROM documents WHERE id = ?1", [child])
            .map_err(db_error)?;
    }
    Ok(())
}

/// A logical payload cap bounds user content independently of SQLite page reuse.
fn check_payload_budget(connection: &Connection) -> io::Result<()> {
    let bytes: i64 = connection
        .query_row(
            "SELECT coalesce(sum(length(CAST(payload AS BLOB))), 0) FROM documents",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    if bytes > MAX_TOTAL_PAYLOAD_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::StorageFull,
            "Context payload budget exceeded; answer was not saved",
        ));
    }
    Ok(())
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

/// Only alphanumeric tokens enter MATCH; quoted terms cannot supply FTS syntax.
fn search_expression(query: &str) -> io::Result<Option<String>> {
    if query.len() > MAX_SEARCH_QUERY_BYTES {
        return Err(input("Recall query exceeds 512 bytes"));
    }
    let mut terms = Vec::<String>::new();
    for token in query.split(|character: char| !character.is_alphanumeric()) {
        if token.is_empty() || token.len() > MAX_SEARCH_TERM_BYTES {
            continue;
        }
        let normalized = token.to_lowercase();
        if !terms.contains(&normalized) {
            terms.push(normalized);
        }
        if terms.len() == MAX_SEARCH_TERMS {
            break;
        }
    }
    if terms.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        terms
            .iter()
            .map(|term| format!("\"{term}\""))
            .collect::<Vec<_>>()
            .join(" OR "),
    ))
}

/// Only explicit lexical references route a stored activity. Deictic requests
/// without a named referent ask for clarification instead of guessing from a
/// recently discussed but potentially unrelated activity.
fn activity_terms(prompt: &str) -> (Vec<String>, bool) {
    let mut end = prompt.len().min(MAX_SEARCH_QUERY_BYTES);
    while !prompt.is_char_boundary(end) {
        end -= 1;
    }
    let words: Vec<String> = prompt[..end]
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect();
    let distinctive = |word: &str| {
        word.len() >= 3
            && word.len() <= 48
            && !matches!(
                word,
                "the"
                    | "and"
                    | "for"
                    | "with"
                    | "from"
                    | "into"
                    | "about"
                    | "that"
                    | "this"
                    | "these"
                    | "those"
                    | "what"
                    | "when"
                    | "where"
                    | "which"
                    | "would"
                    | "could"
                    | "should"
                    | "please"
                    | "tell"
                    | "show"
                    | "help"
                    | "need"
                    | "want"
                    | "plan"
                    | "continue"
                    | "return"
                    | "back"
                    | "again"
                    | "earlier"
                    | "previous"
                    | "topic"
                    | "project"
                    | "activity"
                    | "thing"
                    | "some"
                    | "new"
                    | "more"
                    | "still"
                    | "already"
                    | "after"
                    | "before"
                    | "then"
                    | "have"
                    | "will"
                    | "were"
                    | "been"
                    | "your"
                    | "mine"
                    | "ours"
                    | "today"
                    | "yesterday"
                    | "tomorrow"
                    | "happened"
                    | "same"
                    | "other"
                    | "just"
                    | "only"
                    | "also"
                    | "there"
                    | "here"
                    | "does"
                    | "doesn"
                    | "did"
                    | "didn"
                    | "can"
                    | "not"
                    | "are"
                    | "was"
                    | "how"
                    | "why"
                    | "who"
                    | "all"
                    | "any"
                    | "its"
                    | "our"
                    | "you"
                    | "me"
                    | "let"
                    | "switch"
                    | "focus"
                    | "discuss"
                    | "work"
                    | "working"
                    | "status"
                    | "update"
                    | "question"
                    | "answer"
            )
    };
    for (index, word) in words.iter().enumerate() {
        let explicit = (word == "back" || word == "return")
            && words.get(index + 1).is_some_and(|next| next == "to")
            || matches!(word.as_str(), "about" | "regarding");
        if explicit {
            let start = if word == "back" || word == "return" {
                index + 2
            } else {
                index + 1
            };
            if let Some(anchor) = words
                .iter()
                .skip(start)
                .take(4)
                .find(|term| distinctive(term))
            {
                return (vec![anchor.clone()], false);
            }
            return (Vec::new(), true);
        }
    }
    let mut terms = Vec::new();
    for word in &words {
        if distinctive(word) && !terms.contains(word) {
            terms.push(word.clone());
            if terms.len() == MAX_SEARCH_TERMS {
                break;
            }
        }
    }
    let ambiguous = terms.is_empty()
        && words.iter().any(|word| {
            matches!(
                word.as_str(),
                "it" | "that"
                    | "this"
                    | "those"
                    | "them"
                    | "there"
                    | "earlier"
                    | "previous"
                    | "continue"
                    | "again"
                    | "back"
            )
        });
    (terms, ambiguous)
}

fn activity_overlap(text: &str, terms: &[String]) -> usize {
    let words: HashSet<String> = text
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect();
    terms.iter().filter(|term| words.contains(*term)).count()
}

fn create_schema(connection: &mut Connection) -> io::Result<()> {
    create_schema_for_version(connection, VERSION)
}

fn create_schema_for_version(connection: &mut Connection, version: i64) -> io::Result<()> {
    connection
        .execute_batch("PRAGMA foreign_keys = ON")
        .map_err(db_error)?;
    let transaction = connection.transaction().map_err(db_error)?;
    let count: i64 = transaction
        .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
        .map_err(db_error)?;
    if count != 0 {
        return Err(invalid("Unversioned database is not empty"));
    }
    transaction
        .execute_batch(if version >= DIAGNOSTIC_PREVIOUS_VERSION {
            SCHEMA
        } else {
            V8_SCHEMA
        })
        .map_err(db_error)?;
    transaction.execute_batch(INDEX).map_err(db_error)?;
    transaction.execute_batch(EXPIRY_COLUMN).map_err(db_error)?;
    transaction.execute_batch(FTS_SCHEMA).map_err(db_error)?;
    if version >= DERIVED_VERSION {
        transaction
            .execute_batch(DERIVED_SCHEMA)
            .map_err(db_error)?;
    }
    if version >= MAINTENANCE_VERSION {
        transaction
            .execute_batch(MAINTENANCE_SCHEMA)
            .map_err(db_error)?;
    }
    if version >= TURN_KEY_PREVIOUS_VERSION {
        chats::initialize_chat(&transaction, false)?;
    }
    if version >= LIFECYCLE_PREVIOUS_VERSION {
        transaction
            .execute_batch(TURN_KEY_SCHEMA)
            .map_err(db_error)?;
    }
    if version >= VERSION {
        transaction
            .execute_batch(CHAT_LIFECYCLE_SCHEMA)
            .map_err(db_error)?;
    }
    transaction
        .execute_batch(&format!("PRAGMA user_version = {version}"))
        .map_err(db_error)?;
    transaction.commit().map_err(db_error)
}

/// Recognize only the exact v1 table written by the former MemoryStore. Invalid
/// or unfamiliar files remain byte-for-byte unchanged rather than being reset.
fn validate_v1(connection: &Connection) -> io::Result<()> {
    if schema_objects(connection)? != vec![("table".into(), "exchanges".into(), V1_SCHEMA.into())] {
        return Err(invalid("Unexpected legacy exchange schema"));
    }
    let count: i64 = connection
        .query_row("SELECT count(*) FROM exchanges", [], |row| row.get(0))
        .map_err(db_error)?;
    if count > MAX_DOCUMENTS {
        return Err(invalid("Legacy exchange count exceeds retention limit"));
    }
    let mut statement = connection
        .prepare("SELECT id, created_at, user_message, final_answer, tool_backed FROM exchanges ORDER BY id")
        .map_err(db_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .map_err(db_error)?;
    for row in rows {
        let (id, created_at, request, answer, tool_backed) = row.map_err(db_error)?;
        if id <= 0
            || created_at.is_empty()
            || !matches!(tool_backed, 0 | 1)
            || ExchangePayload::new(&request, &answer).is_err()
        {
            return Err(invalid("Invalid legacy exchange"));
        }
    }
    Ok(())
}

/// One transaction converts the old table directly into the current schema.
/// Explicit IDs and text are copied without rewriting or truncation; any
/// encoding, index, or schema failure rolls the entire file back to v1.
fn migrate_v1(connection: &mut Connection) -> io::Result<()> {
    migrate_v1_steps(connection, || Ok(()))
}

/// The completion hook lets a fixture fail after the full copy and index
/// build, proving SQLite restores the original v1 file on late failure.
fn migrate_v1_steps(
    connection: &mut Connection,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    validate_v1(&transaction)?;
    let rows = {
        let mut statement = transaction.prepare(
            "SELECT id, created_at, user_message, final_answer, tool_backed FROM exchanges ORDER BY id"
        ).map_err(db_error)?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?
    };
    for schema in [
        SCHEMA,
        INDEX,
        EXPIRY_COLUMN,
        FTS_SCHEMA,
        DERIVED_SCHEMA,
        MAINTENANCE_SCHEMA,
    ] {
        transaction.execute_batch(schema).map_err(db_error)?;
    }
    for (id, created_at, request, answer, tool_backed) in &rows {
        let payload = serde_json::to_string(&ExchangePayload::new(request, answer)?)
            .map_err(|_| invalid("Legacy exchange cannot be encoded"))?;
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err(invalid("Legacy exchange exceeds current payload limit"));
        }
        transaction.execute(
            "INSERT INTO documents (id, kind, created_at, updated_at, scope, source, revision, lifecycle, tool_backed, payload) VALUES (?1, 'exchange', ?2, ?2, 'normal', 'user_turn', 1, 'active', ?3, ?4)",
            params![id, created_at, tool_backed, payload],
        ).map_err(db_error)?;
    }
    check_payload_budget(&transaction)?;
    backfill_fts(&transaction)?;
    chats::initialize_chat(&transaction, true)?;
    transaction
        .execute_batch(TURN_KEY_SCHEMA)
        .map_err(db_error)?;
    transaction
        .execute_batch(CHAT_LIFECYCLE_SCHEMA)
        .map_err(db_error)?;
    transaction
        .execute_batch("DROP TABLE exchanges")
        .map_err(db_error)?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {VERSION}"))
        .map_err(db_error)?;
    validate_v9_index(&transaction)?;
    let migrated_count: i64 = transaction
        .query_row("SELECT count(*) FROM documents", [], |row| row.get(0))
        .map_err(db_error)?;
    if migrated_count != rows.len() as i64 {
        return Err(invalid("Legacy exchange count changed during migration"));
    }
    let mut copied = transaction
        .prepare(
            "SELECT id, created_at, updated_at, tool_backed, payload FROM documents ORDER BY id",
        )
        .map_err(db_error)?;
    let copied_rows = copied
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    if copied_rows.len() != rows.len() {
        return Err(invalid("Legacy exchange copy is incomplete"));
    }
    for (source, copied) in rows.iter().zip(copied_rows) {
        let (id, created_at, request, answer, tool_backed) = source;
        let payload: ExchangePayload = serde_json::from_str(&copied.4)
            .map_err(|_| invalid("Legacy exchange copy has invalid JSON"))?;
        if copied.0 != *id
            || copied.1 != *created_at
            || copied.2 != *created_at
            || copied.3 != *tool_backed
            || payload.request != *request
            || payload.answer != *answer
        {
            return Err(invalid("Legacy exchange changed during migration"));
        }
    }
    drop(copied);
    before_commit()?;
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
    if !matches!(
        version,
        EXCHANGE_VERSION
            | LEGACY_VERSION
            | PREVIOUS_VERSION
            | DERIVED_VERSION
            | MAINTENANCE_VERSION
            | DIAGNOSTIC_PREVIOUS_VERSION
            | PROJECT_SOURCE_PREVIOUS_VERSION
            | CHAT_PREVIOUS_VERSION
            | TURN_KEY_PREVIOUS_VERSION
            | LIFECYCLE_PREVIOUS_VERSION
            | VERSION
    ) {
        return Err(invalid("Unsupported context database version"));
    }
    if version == EXCHANGE_VERSION {
        return validate_v1(connection);
    }
    if matches!(
        version,
        VERSION
            | LIFECYCLE_PREVIOUS_VERSION
            | TURN_KEY_PREVIOUS_VERSION
            | CHAT_PREVIOUS_VERSION
            | PROJECT_SOURCE_PREVIOUS_VERSION
            | DIAGNOSTIC_PREVIOUS_VERSION
    ) {
        if version >= TURN_KEY_PREVIOUS_VERSION {
            validate_chat_schema(connection, version)?;
        } else {
            validate_v9_schema(connection)?;
        }
        validate_documents(connection, true, true)?;
        if version >= CHAT_PREVIOUS_VERSION {
            project_source::validate_collection(connection)?;
        }
        validate_derived(connection)?;
        validate_maintenance_sources(connection)?;
        if version >= TURN_KEY_PREVIOUS_VERSION {
            chats::validate_chats(connection)?;
        }
        return Ok(());
    }
    if version == MAINTENANCE_VERSION {
        validate_v8_schema(connection)?;
        validate_documents(connection, true, true)?;
        validate_derived(connection)?;
        validate_maintenance_sources(connection)?;
        return Ok(());
    }
    if version == DERIVED_VERSION {
        validate_v7_schema(connection)?;
        validate_documents(connection, true, true)?;
        validate_derived(connection)?;
        return Ok(());
    }
    if version == PREVIOUS_VERSION {
        validate_v6_schema(connection)?;
        validate_documents(connection, true, false)?;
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
            ("table".into(), "documents".into(), V8_SCHEMA.into()),
            ("index".into(), "documents_scope_id".into(), INDEX.into()),
        ]
    {
        return Err(invalid("Unexpected context database schema"));
    }
    validate_documents(connection, false, false)
}

fn database_version(connection: &Connection) -> io::Result<i64> {
    connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db_error)
}

fn now_utc(connection: &Connection) -> io::Result<String> {
    connection
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')", [], |row| {
            row.get(0)
        })
        .map_err(db_error)
}

/// Validate primary records before trusting them as a source for an index rebuild.
fn validate_documents(
    connection: &Connection,
    has_expiry: bool,
    allow_derived: bool,
) -> io::Result<()> {
    let version = database_version(connection)?;
    let allow_diagnostic = version >= PROJECT_SOURCE_PREVIOUS_VERSION;
    let allow_project_source = version >= CHAT_PREVIOUS_VERSION;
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
        if kind == "diagnostic" {
            if !allow_diagnostic
                || scope != "normal"
                || source != "sandbox_diagnostic"
                || revision != 1
                || lifecycle != "active"
                || tool_backed != 1
                || expires_at.is_some()
                || created_at.len() != 24
                || !created_at.ends_with('Z')
            {
                return Err(invalid("Invalid diagnostic document metadata"));
            }
            diagnostic::parse(&payload)?;
            continue;
        }
        if kind == "project_source" {
            if !allow_project_source {
                return Err(invalid("Project source requires the current schema"));
            }
            project_source::validate_document(
                connection,
                id,
                &scope,
                &source,
                revision,
                &lifecycle,
                tool_backed,
                &payload,
                &created_at,
                &updated_at,
                &expires_at,
            )?;
            continue;
        }
        if allow_derived
            && matches!(
                kind.as_str(),
                "observation" | "episode" | "knowledge" | "task"
            )
        {
            continue;
        }
        if (!has_expiry && kind == "correction")
            || !((kind == "exchange" && source == "user_turn" && revision == 1)
                || (kind == "correction"
                    && source == "user_correction"
                    && revision > 1
                    && tool_backed == 0))
            || scope != "normal"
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
        if let Some(expiry) = &expires_at {
            let canonical: Option<String> = connection
                .query_row(
                    "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1)",
                    [expiry],
                    |row| row.get(0),
                )
                .map_err(db_error)?;
            if canonical.as_deref() != Some(expiry) {
                return Err(invalid("Invalid context expiry"));
            }
        }
        // Version 5 accepted any updated_at text; migration must preserve it,
        // including an empty value, rather than silently narrowing that contract.
        let _ = updated_at;
        if kind == "exchange" {
            parse_exchange(id, created_at, tool_backed, &payload)?;
        } else {
            parse_correction(id, &payload)?;
        }
    }
    if allow_diagnostic {
        diagnostic::validate_collection(connection)?;
    }
    let mut statement = connection
        .prepare(
            "SELECT c.revision, p.revision, p.lifecycle FROM documents c LEFT JOIN documents p \
         ON p.id = json_extract(c.payload, '$.source_id') WHERE c.kind = 'correction'",
        )
        .map_err(db_error)?;
    let edges = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })
        .map_err(db_error)?;
    for edge in edges {
        let (revision, parent_revision, parent_lifecycle) = edge.map_err(db_error)?;
        if parent_revision.and_then(|value| value.checked_add(1)) != Some(revision)
            || parent_lifecycle.as_deref() != Some("superseded")
        {
            return Err(invalid("Invalid correction provenance"));
        }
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
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    transaction.execute_batch(EXPIRY_COLUMN).map_err(db_error)?;
    transaction.execute_batch(FTS_SCHEMA).map_err(db_error)?;
    backfill_fts(&transaction)?;
    before_commit()?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {PREVIOUS_VERSION}"))
        .map_err(db_error)?;
    transaction.commit().map_err(db_error)
}

fn backfill_fts(connection: &Connection) -> io::Result<()> {
    let sql = format!(
        "{LINEAGE_SQL} SELECT d.id, d.revision, d.created_at, d.tool_backed, d.payload, d.kind \
        FROM documents d JOIN lineage l ON l.id = d.id WHERE d.lifecycle = 'active' ORDER BY d.id"
    );
    let mut statement = connection.prepare(&sql).map_err(db_error)?;
    let rows = statement
        .query_map([now_utc(connection)?], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(db_error)?;
    for row in rows {
        let (id, revision, created_at, tool_backed, payload, kind) = row.map_err(db_error)?;
        let document = parse_recall(id, revision, created_at, tool_backed, &payload, &kind)?;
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
    if database_version(connection)? >= TURN_KEY_PREVIOUS_VERSION {
        validate_chat_schema(connection, database_version(connection)?)?;
        chats::validate_chats(connection)?;
    } else {
        validate_v9_schema(connection)?;
    }
    validate_maintenance_sources(connection)?;
    validate_documents(connection, true, true)?;
    validate_derived(connection)?;
    let transaction = connection.transaction().map_err(db_error)?;
    transaction
        .execute("DELETE FROM document_fts", [])
        .map_err(db_error)?;
    backfill_fts(&transaction)?;
    rebuild_derived_index(&transaction)?;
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
    create_schema_for_version(&mut expected, PREVIOUS_VERSION)?;
    if schema_objects(connection)? != schema_objects(&expected)? {
        return Err(invalid("Unexpected context database schema"));
    }
    Ok(())
}

fn validate_v7_schema(connection: &Connection) -> io::Result<()> {
    let mut expected = Connection::open_in_memory().map_err(db_error)?;
    create_schema_for_version(&mut expected, DERIVED_VERSION)?;
    if schema_objects(connection)? != schema_objects(&expected)? {
        return Err(invalid("Unexpected context database schema"));
    }
    validate_context_metadata(connection)
}

fn validate_context_metadata(connection: &Connection) -> io::Result<()> {
    let metadata: (i64, i64, i64) = connection
        .query_row(
            "SELECT id, clear_cutoff, generation FROM context_meta",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(db_error)?;
    let highest_assigned_id: i64 = connection
        .query_row(
            "SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'documents'), 0)",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    if metadata.0 != 1
        || metadata.1 < 0
        || metadata.2 < 0
        || metadata.1 > highest_assigned_id
        || (metadata.2 == 0 && metadata.1 != 0)
        || connection
            .query_row("SELECT count(*) FROM context_meta", [], |row| {
                row.get::<_, i64>(0)
            })
            .map_err(db_error)?
            != 1
    {
        return Err(invalid("Invalid context metadata"));
    }
    Ok(())
}

fn validate_v8_schema(connection: &Connection) -> io::Result<()> {
    let mut expected = Connection::open_in_memory().map_err(db_error)?;
    create_schema_for_version(&mut expected, MAINTENANCE_VERSION)?;
    if schema_objects(connection)? != schema_objects(&expected)? {
        return Err(invalid("Unexpected context database schema"));
    }
    validate_context_metadata(connection)
}

fn validate_v9_schema(connection: &Connection) -> io::Result<()> {
    let mut expected = Connection::open_in_memory().map_err(db_error)?;
    create_schema_for_version(&mut expected, DIAGNOSTIC_PREVIOUS_VERSION)?;
    if schema_objects(connection)? != schema_objects(&expected)? {
        return Err(invalid("Unexpected context database schema"));
    }
    // The shared context metadata checks are otherwise identical to v7.
    validate_context_metadata(connection)
}

fn validate_chat_schema(connection: &Connection, version: i64) -> io::Result<()> {
    let mut expected = Connection::open_in_memory().map_err(db_error)?;
    create_schema_for_version(&mut expected, version)?;
    if schema_objects(connection)? != schema_objects(&expected)? {
        return Err(invalid("Unexpected chat context database schema"));
    }
    validate_context_metadata(connection)
}

fn upgrade_v6(connection: &mut Connection) -> io::Result<()> {
    upgrade_v6_steps(connection, || Ok(()))
}

fn upgrade_v6_steps(
    connection: &mut Connection,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    transaction
        .execute_batch(DERIVED_SCHEMA)
        .map_err(db_error)?;
    // Existing v6 search data is derived state. Rebuild it inside the
    // migration so an interrupted or stale index cannot outlive the upgrade.
    transaction
        .execute("DELETE FROM document_fts", [])
        .map_err(db_error)?;
    backfill_fts(&transaction)?;
    before_commit()?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {DERIVED_VERSION}"))
        .map_err(db_error)?;
    transaction.commit().map_err(db_error)
}

fn upgrade_v7(connection: &mut Connection) -> io::Result<()> {
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    transaction
        .execute_batch(MAINTENANCE_SCHEMA)
        .map_err(db_error)?;
    // Existing derived edges may have been created by source fixtures or
    // owner corrections. Preserve their consumed revisions before a later
    // forget removes the edge and would otherwise permit regeneration.
    transaction.execute(
        "INSERT OR IGNORE INTO maintenance_sources(source_id, source_revision) SELECT e.parent_id, e.parent_revision FROM derived_edges e JOIN documents d ON d.id = e.child_id JOIN documents p ON p.id = e.parent_id WHERE d.kind IN ('episode', 'knowledge', 'task') AND p.kind IN ('exchange', 'correction', 'observation')",
        [],
    ).map_err(db_error)?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {MAINTENANCE_VERSION}"))
        .map_err(db_error)?;
    transaction.commit().map_err(db_error)
}

/// Version 9 raises the encoded payload ceiling so every valid legacy v1
/// exchange, including control-character-heavy text, has a lossless home.
fn upgrade_v8(connection: &mut Connection) -> io::Result<()> {
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    validate_v8_schema(&transaction)?;
    let prior_sequence: i64 = transaction
        .query_row(
            "SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'documents'), 0)",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    transaction
        .execute_batch("ALTER TABLE documents RENAME TO documents_v8")
        .map_err(db_error)?;
    transaction.execute_batch(SCHEMA).map_err(db_error)?;
    transaction.execute_batch(EXPIRY_COLUMN).map_err(db_error)?;
    transaction.execute(
        "INSERT INTO documents (id, kind, created_at, updated_at, scope, source, revision, lifecycle, tool_backed, payload, expires_at) SELECT id, kind, created_at, updated_at, scope, source, revision, lifecycle, tool_backed, payload, expires_at FROM documents_v8",
        [],
    ).map_err(db_error)?;
    transaction
        .execute_batch("DROP TABLE documents_v8")
        .map_err(db_error)?;
    transaction.execute_batch(INDEX).map_err(db_error)?;
    transaction
        .execute("DELETE FROM sqlite_sequence WHERE name = 'documents'", [])
        .map_err(db_error)?;
    transaction
        .execute(
            "INSERT INTO sqlite_sequence(name, seq) VALUES ('documents', ?1)",
            [prior_sequence],
        )
        .map_err(db_error)?;
    transaction
        .execute("DELETE FROM document_fts", [])
        .map_err(db_error)?;
    backfill_fts(&transaction)?;
    rebuild_derived_index(&transaction)?;
    transaction
        .execute_batch(&format!(
            "PRAGMA user_version = {DIAGNOSTIC_PREVIOUS_VERSION}"
        ))
        .map_err(db_error)?;
    validate_v9_index(&transaction)?;
    transaction.commit().map_err(db_error)
}

/// Version 10 adds a validated compact sandbox outcome kind without changing
/// the table layout or rewriting existing documents. The marker is committed
/// atomically so a failed upgrade leaves the v9 brain intact.
fn upgrade_v9(connection: &mut Connection) -> io::Result<()> {
    upgrade_v9_steps(connection, || Ok(()))
}

fn upgrade_v9_steps(
    connection: &mut Connection,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    validate_v9_index(connection)?;
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    transaction
        .execute_batch(&format!(
            "PRAGMA user_version = {PROJECT_SOURCE_PREVIOUS_VERSION}"
        ))
        .map_err(db_error)?;
    before_commit()?;
    transaction.commit().map_err(db_error)
}

/// Version 11 admits bounded project-source metadata without rewriting any
/// historical row. The marker and validation share one transaction.
fn upgrade_v10(connection: &mut Connection) -> io::Result<()> {
    upgrade_v10_steps(connection, || Ok(()))
}

fn upgrade_v10_steps(
    connection: &mut Connection,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    validate_v9_index(connection)?;
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {CHAT_PREVIOUS_VERSION}"))
        .map_err(db_error)?;
    before_commit()?;
    transaction.commit().map_err(db_error)
}

/// Version 12 introduces chat metadata and one membership per surviving
/// eligible exchange. Both tables and the marker commit together; no exchange
/// payload, source edge or FTS row is rewritten.
fn upgrade_v11(connection: &mut Connection) -> io::Result<()> {
    upgrade_v11_steps(connection, || Ok(()))
}

fn upgrade_v11_steps(
    connection: &mut Connection,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    validate_v9_index(connection)?;
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    chats::initialize_chat(&transaction, true)?;
    transaction
        .execute_batch(&format!(
            "PRAGMA user_version = {TURN_KEY_PREVIOUS_VERSION}"
        ))
        .map_err(db_error)?;
    chats::validate_chats(&transaction)?;
    before_commit()?;
    transaction.commit().map_err(db_error)
}

/// Version 13 reserves a unique durable key for a committed turn. Existing
/// pairs remain unkeyed because their old clients had no retry identity.
fn upgrade_v12(connection: &mut Connection) -> io::Result<()> {
    validate_v9_index(connection)?;
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    transaction
        .execute_batch(TURN_KEY_SCHEMA)
        .map_err(db_error)?;
    transaction
        .execute_batch(&format!(
            "PRAGMA user_version = {LIFECYCLE_PREVIOUS_VERSION}"
        ))
        .map_err(db_error)?;
    chats::validate_chats(&transaction)?;
    transaction.commit().map_err(db_error)
}

/// Version 14 adds bounded per-chat reset and gap metadata without touching
/// existing payloads, IDs or the v13 retry keys.
fn upgrade_v13(connection: &mut Connection) -> io::Result<()> {
    upgrade_v13_steps(connection, || Ok(()))
}

fn upgrade_v13_steps(
    connection: &mut Connection,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    validate_v9_index(connection)?;
    let transaction = MigrationTransaction::begin(connection).map_err(db_error)?;
    transaction
        .execute_batch(CHAT_LIFECYCLE_SCHEMA)
        .map_err(db_error)?;
    transaction
        .execute_batch(&format!("PRAGMA user_version = {VERSION}"))
        .map_err(db_error)?;
    chats::validate_chats(&transaction)?;
    before_commit()?;
    transaction.commit().map_err(db_error)
}

fn validate_maintenance_sources(connection: &Connection) -> io::Result<()> {
    let invalid_count: i64 = connection.query_row(
        "SELECT count(*) FROM maintenance_sources m LEFT JOIN documents d ON d.id = m.source_id WHERE d.id IS NULL OR d.revision != m.source_revision OR d.kind NOT IN ('exchange', 'correction', 'observation')",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    let count: i64 = connection
        .query_row("SELECT count(*) FROM maintenance_sources", [], |row| {
            row.get(0)
        })
        .map_err(db_error)?;
    if invalid_count != 0 || count > 884 {
        return Err(invalid("Invalid maintenance source marker"));
    }
    Ok(())
}

fn validate_v9_index(connection: &Connection) -> io::Result<()> {
    let version = database_version(connection)?;
    if version >= TURN_KEY_PREVIOUS_VERSION {
        validate_chat_schema(connection, version)?;
        chats::validate_chats(connection)?;
    } else {
        validate_v9_schema(connection)?;
    }
    validate_maintenance_sources(connection)?;
    validate_index_contents(connection)
}

fn validate_index_contents(connection: &Connection) -> io::Result<()> {
    validate_documents(connection, true, true)?;
    validate_derived(connection)?;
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
    let sql = format!(
        "{LINEAGE_SQL} SELECT d.id, d.revision, d.created_at, d.tool_backed, d.payload, d.kind \
        FROM documents d JOIN lineage l ON l.id = d.id WHERE d.lifecycle = 'active' ORDER BY d.id"
    );
    let mut statement = connection.prepare(&sql).map_err(db_error)?;
    let records = statement
        .query_map([now_utc(connection)?], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(db_error)?;
    let mut expected = Vec::new();
    for record in records {
        let (id, revision, created_at, tool_backed, payload, kind) = record.map_err(db_error)?;
        expected.push((
            id,
            parse_recall(id, revision, created_at, tool_backed, &payload, &kind)?.request,
        ));
    }
    if indexed != expected {
        return Err(invalid("Context search index is inconsistent"));
    }
    validate_derived_index(connection)?;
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
        connection.execute_batch(V8_SCHEMA).unwrap();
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
        assert_eq!(database_version(&connection).unwrap(), LEGACY_VERSION);
        assert_eq!(schema_objects(&connection).unwrap().len(), 2);
        drop(connection);
        assert!(fs::read(&path).unwrap() == before_bytes);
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
    fn full_transcript_preserves_old_search_and_private_turns_leave_no_durable_text() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut durable = ContextEngine::open_at(&path).unwrap();
        durable
            .commit_exchange("uniqueold", "answer", false)
            .unwrap();
        for _ in 1..MAX_DOCUMENTS {
            durable.commit_exchange("routine", "answer", false).unwrap();
        }
        assert_eq!(
            durable
                .commit_exchange("overflow", "answer", false)
                .unwrap_err()
                .kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(
            durable
                .connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'uniqueold'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            1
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
    fn bounded_literal_recall_finds_old_user_text_and_has_stable_order() {
        let mut engine = ContextEngine::transient().unwrap();
        let old = engine
            .commit_exchange("My Café telescope is blue", "answer", false)
            .unwrap();
        for _ in 0..20 {
            engine
                .commit_exchange("Unrelated recent weather", "answer", false)
                .unwrap();
        }
        let tied = engine
            .commit_exchange("The telescope is blue", "assistant only secretclaim", true)
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET created_at = '2026-01-01T00:00:00.000Z' WHERE id IN (?1, ?2)",
                params![old, tied],
            )
            .unwrap();
        let start = std::time::Instant::now();
        let found = engine.search_recall("café telescope", true).unwrap();
        eprintln!(
            "isolated recall {:?} for {} retained documents",
            start.elapsed(),
            22
        );
        assert!(found.iter().any(|item| item.id == old));
        assert!(
            found
                .iter()
                .all(|item| !item.request.contains("secretclaim"))
        );
        assert_eq!(found, engine.search_recall("café telescope", true).unwrap());
        assert!(
            engine
                .search_recall("telescope", false)
                .unwrap()
                .iter()
                .all(|item| item.id != tied)
        );
        assert!(engine.eligible_recall(tied, 1, false).unwrap().is_none());
        assert!(found.len() <= MAX_SEARCH_RESULTS);
        assert_eq!(engine.search_recall("CAFÉ", true).unwrap()[0].id, old);
        assert_eq!(
            engine.search_recall("!!! *() OR \"", true).unwrap(),
            Vec::new()
        );
        assert!(
            engine
                .search_recall("\"café\" OR (telescope*)", true)
                .unwrap()
                .iter()
                .any(|item| item.id == old)
        );
        assert!(
            engine
                .search_recall(&"x".repeat(MAX_SEARCH_QUERY_BYTES + 1), true)
                .is_err()
        );
    }

    #[test]
    fn recall_filters_expired_superseded_deleted_and_stale_candidates() {
        let mut engine = ContextEngine::transient().unwrap();
        let eligible = engine
            .commit_exchange("amber topic", "answer", false)
            .unwrap();
        let expired = engine
            .commit_exchange("amber expired", "answer", false)
            .unwrap();
        let superseded = engine
            .commit_exchange("amber superseded", "answer", false)
            .unwrap();
        let malformed = engine
            .commit_exchange("amber malformed", "answer", false)
            .unwrap();
        let forgotten = engine
            .commit_exchange("amber forgotten", "answer", false)
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET expires_at = '2020-01-01T00:00:00.000Z' WHERE id = ?1",
                [expired],
            )
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET lifecycle = 'superseded' WHERE id = ?1",
                [superseded],
            )
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET expires_at = '9999-99-99T99:99:99.999Z' WHERE id = ?1",
                [malformed],
            )
            .unwrap();
        engine.forget(forgotten).unwrap();
        let ids: Vec<_> = engine
            .search_recall("amber", true)
            .unwrap()
            .iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(ids, [eligible]);
        let candidate = engine.eligible_recall(eligible, 1, true).unwrap().unwrap();
        assert_eq!(candidate.request, "amber topic");
        engine
            .connection
            .execute(
                "UPDATE documents SET revision = 2 WHERE id = ?1",
                [eligible],
            )
            .unwrap();
        assert!(engine.eligible_recall(eligible, 1, true).unwrap().is_none());
        assert!(engine.eligible_recall(expired, 1, true).unwrap().is_none());
        assert!(
            engine
                .eligible_recall(superseded, 1, true)
                .unwrap()
                .is_none()
        );
        assert!(
            engine
                .eligible_recall(malformed, 1, true)
                .unwrap()
                .is_none()
        );
        assert!(
            engine
                .eligible_recall(forgotten, 1, true)
                .unwrap()
                .is_none()
        );
        assert!(engine.recent_exchanges().unwrap().is_empty());
    }

    #[test]
    fn recall_result_and_query_work_are_capped() {
        let mut engine = ContextEngine::transient().unwrap();
        for _ in 0..MAX_DOCUMENTS {
            engine
                .commit_exchange("repeated target", "answer", false)
                .unwrap();
        }
        let start = std::time::Instant::now();
        let first = engine.search_recall("target", true).unwrap();
        eprintln!(
            "isolated recall {:?} for {MAX_DOCUMENTS} retained documents",
            start.elapsed()
        );
        assert_eq!(first.len(), MAX_SEARCH_RESULTS);
        assert_eq!(first, engine.search_recall("target", true).unwrap());
        assert!(
            search_expression("a b c d e f g h i")
                .unwrap()
                .unwrap()
                .matches(" OR ")
                .count()
                < MAX_SEARCH_TERMS
        );
        assert_eq!(
            search_expression(&"z".repeat(MAX_SEARCH_TERM_BYTES + 1)).unwrap(),
            None
        );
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
        let malformed_id = engine.connection.last_insert_rowid();
        engine.connection.execute("INSERT INTO chat_exchanges(exchange_id, chat_id) SELECT ?1, active_chat_id FROM chat_state WHERE id = 1", [malformed_id]).unwrap();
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
            assert!(fs::read(&path).unwrap() == before);
        }
    }

    #[test]
    fn v1_migration_preserves_ids_timestamps_text_and_tool_markers() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch(V1_SCHEMA).unwrap();
        legacy.execute(
            "INSERT INTO exchanges (id, created_at, user_message, final_answer, tool_backed) VALUES (2, '2026-01-01T00:00:00.000Z', 'café 🦀', 'first answer', 0)",
            [],
        ).unwrap();
        legacy.execute(
            "INSERT INTO exchanges (id, created_at, user_message, final_answer, tool_backed) VALUES (9, '2026-01-01T00:00:00.000Z', 'tool request', 'tool answer', 1)",
            [],
        ).unwrap();
        legacy.execute_batch("PRAGMA user_version = 1").unwrap();
        drop(legacy);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        // The owner can inspect an existing store while persistence is off.
        let mut engine = ContextEngine::open_existing_at(&path).unwrap();
        assert_eq!(database_version(&engine.connection).unwrap(), VERSION);
        let recent = engine.recent_exchanges().unwrap();
        assert_eq!(recent.iter().map(|row| row.id).collect::<Vec<_>>(), [2, 9]);
        assert_eq!(recent[0].created_at, "2026-01-01T00:00:00.000Z");
        assert_eq!(recent[1].created_at, recent[0].created_at);
        assert_eq!(recent[0].request, "café 🦀");
        assert_eq!(recent[0].answer, "first answer");
        assert!(!recent[0].tool_backed);
        assert_eq!(recent[1].request, "tool request");
        assert_eq!(recent[1].answer, "tool answer");
        assert!(recent[1].tool_backed);
        assert_eq!(
            engine
                .list_page(None)
                .unwrap()
                .0
                .iter()
                .map(|row| row.id)
                .collect::<Vec<_>>(),
            [9, 2]
        );
        assert_eq!(engine.owner_search("café").unwrap()[0].id, 2);
        engine.forget(9).unwrap();
        drop(engine);
        let mut reopened = ContextEngine::open_at(&path).unwrap();
        assert_eq!(reopened.recent_exchanges().unwrap().len(), 1);
        assert_eq!(
            reopened.commit_exchange("new", "answer", false).unwrap(),
            10
        );
    }

    #[test]
    fn v1_late_failure_restores_original_file() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch(V1_SCHEMA).unwrap();
        legacy.execute("INSERT INTO exchanges (id, user_message, final_answer, tool_backed) VALUES (7, 'request', 'answer', 1)", []).unwrap();
        legacy.execute_batch("PRAGMA user_version = 1").unwrap();
        drop(legacy);
        let before = fs::read(&path).unwrap();
        let mut connection = Connection::open(&path).unwrap();
        assert!(
            migrate_v1_steps(&mut connection, || Err(io::Error::other(
                "injected late failure"
            )))
            .is_err()
        );
        assert_eq!(database_version(&connection).unwrap(), EXCHANGE_VERSION);
        assert_eq!(
            schema_objects(&connection).unwrap(),
            vec![("table".into(), "exchanges".into(), V1_SCHEMA.into())]
        );
        drop(connection);
        assert!(fs::read(&path).unwrap() == before);
    }

    #[test]
    fn v1_maximum_retained_history_and_escaped_payloads_migrate_losslessly() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(V1_SCHEMA).unwrap();
        let request = "\u{1}".repeat(MAX_REQUEST_BYTES);
        let answer = "\u{1}".repeat(MAX_ANSWER_BYTES);
        let transaction = connection.transaction().unwrap();
        for id in 1..=MAX_DOCUMENTS {
            transaction.execute(
                "INSERT INTO exchanges (id, user_message, final_answer, tool_backed) VALUES (?1, ?2, ?3, ?4)",
                params![id, request, answer, id % 2],
            ).unwrap();
        }
        transaction
            .execute_batch("PRAGMA user_version = 1")
            .unwrap();
        transaction.commit().unwrap();
        migrate_v1(&mut connection).unwrap();
        let count: i64 = connection
            .query_row("SELECT count(*) FROM documents", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, MAX_DOCUMENTS);
        let encoded: String = connection
            .query_row(
                "SELECT payload FROM documents WHERE id = ?1",
                [MAX_DOCUMENTS],
                |row| row.get(0),
            )
            .unwrap();
        let migrated: ExchangePayload = serde_json::from_str(&encoded).unwrap();
        assert_eq!((migrated.request, migrated.answer), (request, answer));
    }

    #[test]
    fn v8_upgrade_preserves_rows_indexes_and_nonreused_ids() {
        let mut connection = Connection::open_in_memory().unwrap();
        create_schema_for_version(&mut connection, MAINTENANCE_VERSION).unwrap();
        let payload =
            serde_json::to_string(&ExchangePayload::new("original café", "answer").unwrap())
                .unwrap();
        for id in [7, 12] {
            connection.execute(
                "INSERT INTO documents (id, kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES (?1, 'exchange', 'normal', 'user_turn', 1, 'active', 0, ?2)",
                params![id, payload],
            ).unwrap();
        }
        backfill_fts(&connection).unwrap();
        connection
            .execute("DELETE FROM documents WHERE id = 12", [])
            .unwrap();
        connection
            .execute("DELETE FROM document_fts WHERE rowid = 12", [])
            .unwrap();
        let before = primary_rows(&connection);
        upgrade_v8(&mut connection).unwrap();
        assert_eq!(primary_rows(&connection), before);
        assert_eq!(
            database_version(&connection).unwrap(),
            DIAGNOSTIC_PREVIOUS_VERSION
        );
        upgrade_v9(&mut connection).unwrap();
        assert_eq!(primary_rows(&connection), before);
        assert_eq!(
            database_version(&connection).unwrap(),
            PROJECT_SOURCE_PREVIOUS_VERSION
        );
        upgrade_v10(&mut connection).unwrap();
        assert_eq!(
            database_version(&connection).unwrap(),
            CHAT_PREVIOUS_VERSION
        );
        let matches: i64 = connection
            .query_row(
                "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'café'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(matches, 1);
        connection.execute(
            "INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)",
            [payload],
        ).unwrap();
        assert_eq!(connection.last_insert_rowid(), 13);
    }

    #[test]
    fn v9_upgrade_failure_preserves_version_and_primary_records() {
        let mut connection = Connection::open_in_memory().unwrap();
        create_schema_for_version(&mut connection, DIAGNOSTIC_PREVIOUS_VERSION).unwrap();
        let payload =
            serde_json::to_string(&ExchangePayload::new("prior lesson", "kept").unwrap()).unwrap();
        connection.execute(
            "INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)",
            [payload],
        ).unwrap();
        backfill_fts(&connection).unwrap();
        let before = primary_rows(&connection);

        let error = upgrade_v9_steps(&mut connection, || {
            Err(io::Error::other("injected failure"))
        });
        assert!(error.is_err());
        assert_eq!(
            database_version(&connection).unwrap(),
            DIAGNOSTIC_PREVIOUS_VERSION
        );
        assert_eq!(primary_rows(&connection), before);

        upgrade_v9(&mut connection).unwrap();
        assert_eq!(
            database_version(&connection).unwrap(),
            PROJECT_SOURCE_PREVIOUS_VERSION
        );
        upgrade_v10(&mut connection).unwrap();
        assert_eq!(
            database_version(&connection).unwrap(),
            CHAT_PREVIOUS_VERSION
        );
        assert_eq!(primary_rows(&connection), before);
    }

    #[test]
    fn v10_source_marker_upgrade_rolls_back_and_preserves_records() {
        let mut connection = Connection::open_in_memory().unwrap();
        create_schema_for_version(&mut connection, PROJECT_SOURCE_PREVIOUS_VERSION).unwrap();
        let exchange =
            serde_json::to_string(&ExchangePayload::new("owner note", "kept").unwrap()).unwrap();
        connection.execute(
            "INSERT INTO documents(id, kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES (19, 'exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)",
            [exchange],
        ).unwrap();
        backfill_fts(&connection).unwrap();
        let before = primary_rows(&connection);
        assert!(
            upgrade_v10_steps(&mut connection, || Err(io::Error::other(
                "injected failure"
            )))
            .is_err()
        );
        assert_eq!(
            database_version(&connection).unwrap(),
            PROJECT_SOURCE_PREVIOUS_VERSION
        );
        assert_eq!(primary_rows(&connection), before);
        upgrade_v10(&mut connection).unwrap();
        assert_eq!(
            database_version(&connection).unwrap(),
            CHAT_PREVIOUS_VERSION
        );
        assert_eq!(primary_rows(&connection), before);
        assert_eq!(
            connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE rowid = 19",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        connection.execute(
            "INSERT INTO documents(kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('project_source', 'normal', 'project_document', 1, 'active', 0, '{}')",
            [],
        ).unwrap();
        assert!(validate_existing(&connection).is_err());
    }

    #[test]
    fn v10_general_and_separate_project_fixtures_keep_ids_and_payloads() {
        let directory = private_dir();
        for name in ["general.db", "project-a.db", "project-b.db"] {
            let path = directory.path().join(name);
            let mut engine = ContextEngine::open_at(&path).unwrap();
            let original = engine
                .commit_exchange("owner note", "original answer", false)
                .unwrap();
            engine.correct(original, 1, "owner correction").unwrap();
            let source = engine
                .commit_exchange("architecture cue", "separate answer", false)
                .unwrap();
            let candidate = DerivedCandidate {
                kind: DerivedKind::Knowledge,
                text: format!("{name} architecture"),
                attribution: Attribution::UncertainInference,
                origin: None,
                sources: vec![(source, 1)],
            };
            engine
                .commit_consolidation(engine.authority_epoch(), &candidate, None, None)
                .unwrap();
            let before = primary_rows(&engine.connection);
            engine
                .connection
                .execute_batch(&format!(
                    "DROP TABLE chat_lifecycle; DROP TABLE chat_exchanges; DROP TABLE chat_state; DROP TABLE chats; PRAGMA user_version = {PROJECT_SOURCE_PREVIOUS_VERSION}"
                ))
                .unwrap();
            drop(engine);
            let backup = directory.path().join(format!("{name}.backup"));
            fs::copy(&path, &backup).unwrap();
            fs::set_permissions(&backup, fs::Permissions::from_mode(0o600)).unwrap();
            let reopened = ContextEngine::open_at(&path).unwrap();
            assert_eq!(database_version(&reopened.connection).unwrap(), VERSION);
            assert_eq!(primary_rows(&reopened.connection), before);
            let assigned: i64 = reopened
                .connection
                .query_row("SELECT count(*) FROM chat_exchanges", [], |row| row.get(0))
                .unwrap();
            assert_eq!(assigned, 2);
            assert_eq!(reopened.search_recall("correction", true).unwrap().len(), 1);
            assert_eq!(
                reopened.derived_recall("architecture", None).unwrap().len(),
                1
            );
            assert!(!fs::read(&backup).unwrap().is_empty());
        }
    }

    #[test]
    fn v11_chat_migration_preserves_rows_and_rolls_back_on_late_failure() {
        let directory = private_dir();
        let path = directory.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let first = engine
            .commit_exchange("first note", "first answer", false)
            .unwrap();
        engine.correct(first, 1, "corrected note").unwrap();
        let second = engine
            .commit_exchange("second note", "second answer", false)
            .unwrap();
        let before = primary_rows(&engine.connection);
        // Recreate the exact v11 layout while retaining the v11-compatible
        // document and index rows produced above.
        engine.connection.execute_batch(&format!(
            "DROP TABLE chat_lifecycle; DROP TABLE chat_exchanges; DROP TABLE chat_state; DROP TABLE chats; PRAGMA user_version = {CHAT_PREVIOUS_VERSION}"
        )).unwrap();
        drop(engine);
        let original_bytes = fs::read(&path).unwrap();
        let mut connection = Connection::open(&path).unwrap();
        assert!(
            upgrade_v11_steps(&mut connection, || Err(io::Error::other(
                "injected late failure"
            )))
            .is_err()
        );
        assert_eq!(
            database_version(&connection).unwrap(),
            CHAT_PREVIOUS_VERSION
        );
        assert_eq!(primary_rows(&connection), before);
        drop(connection);
        assert!(fs::read(&path).unwrap() == original_bytes);

        let mut migrated = ContextEngine::open_at(&path).unwrap();
        assert_eq!(primary_rows(&migrated.connection), before);
        let (earlier, _) = migrated.active_chat().unwrap();
        assert_eq!(earlier.title, "Earlier conversation");
        assert_eq!(earlier.completeness, "legacy_unknown");
        let members: Vec<i64> = migrated
            .connection
            .prepare("SELECT exchange_id FROM chat_exchanges ORDER BY exchange_id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(members, [first, second]);
        assert_eq!(migrated.list_chats().unwrap().len(), 1);
        let created = migrated.create_chat("Separate topic").unwrap();
        assert_eq!(migrated.inspect_chat(&created.id).unwrap(), Some(created));
        let next = migrated.commit_exchange("later", "answer", false).unwrap();
        let owner: String = migrated
            .connection
            .query_row(
                "SELECT chat_id FROM chat_exchanges WHERE exchange_id = ?1",
                [next],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(owner, earlier.id);
        drop(migrated);
        let reopened = ContextEngine::open_at(&path).unwrap();
        assert_eq!(reopened.list_chats().unwrap().len(), 2);
        assert_eq!(primary_rows(&reopened.connection).len(), before.len() + 1);
        reopened
            .connection
            .execute("DELETE FROM chat_exchanges WHERE exchange_id = ?1", [first])
            .unwrap();
        drop(reopened);
        assert!(ContextEngine::open_at(&path).is_err());
    }

    #[test]
    fn old_multistep_upgrade_is_one_rollback_boundary() {
        let directory = private_dir();
        let path = directory.path().join("memory.db");
        version_five_fixture(&path);
        let mut connection = Connection::open(&path).unwrap();
        let before = primary_rows(&connection);
        assert!(
            upgrade_to_chat_schema_steps(&mut connection, || {
                Err(io::Error::other("injected after all version hops"))
            })
            .is_err()
        );
        assert_eq!(database_version(&connection).unwrap(), LEGACY_VERSION);
        assert_eq!(schema_objects(&connection).unwrap().len(), 2);
        assert_eq!(primary_rows(&connection), before);
        drop(connection);
        let engine = ContextEngine::open_at(&path).unwrap();
        assert_eq!(database_version(&engine.connection).unwrap(), VERSION);
        assert_eq!(
            engine.active_chat().unwrap().0.title,
            "Earlier conversation"
        );
    }

    #[test]
    fn every_supported_document_version_backfills_one_chat_without_rewriting_rows() {
        let directory = private_dir();
        for version in PREVIOUS_VERSION..=CHAT_PREVIOUS_VERSION {
            let path = directory.path().join(format!("v{version}.db"));
            let mut connection = Connection::open(&path).unwrap();
            create_schema_for_version(&mut connection, version).unwrap();
            let payload = serde_json::to_string(
                &ExchangePayload::new("same stable request", "same stable answer").unwrap(),
            )
            .unwrap();
            connection.execute(
                "INSERT INTO documents(id, kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES (7, 'exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)",
                [payload],
            ).unwrap();
            if version >= PREVIOUS_VERSION {
                backfill_fts(&connection).unwrap();
            }
            let before = primary_rows(&connection);
            drop(connection);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            let upgraded = ContextEngine::open_at(&path)
                .unwrap_or_else(|error| panic!("v{version} upgrade failed: {error}"));
            assert_eq!(database_version(&upgraded.connection).unwrap(), VERSION);
            assert_eq!(primary_rows(&upgraded.connection), before);
            assert_eq!(
                upgraded.active_chat().unwrap().0.title,
                "Earlier conversation"
            );
            let member: i64 = upgraded
                .connection
                .query_row("SELECT exchange_id FROM chat_exchanges", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(member, 7);
        }
    }

    #[test]
    fn v12_chat_store_adds_retry_keys_without_rewriting_existing_pairs() {
        let directory = private_dir();
        let path = directory.path().join("v12.db");
        let mut connection = Connection::open(&path).unwrap();
        create_schema_for_version(&mut connection, TURN_KEY_PREVIOUS_VERSION).unwrap();
        let payload = serde_json::to_string(
            &ExchangePayload::new("earlier request", "earlier answer").unwrap(),
        )
        .unwrap();
        connection.execute(
            "INSERT INTO documents(id, kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES (41, 'exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)",
            [payload],
        ).unwrap();
        let chat_id: String = connection
            .query_row(
                "SELECT active_chat_id FROM chat_state WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO chat_exchanges(exchange_id, chat_id) VALUES (41, ?1)",
                [&chat_id],
            )
            .unwrap();
        backfill_fts(&connection).unwrap();
        let before = primary_rows(&connection);
        drop(connection);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        let mut upgraded = ContextEngine::open_at(&path).unwrap();
        assert_eq!(database_version(&upgraded.connection).unwrap(), VERSION);
        assert_eq!(primary_rows(&upgraded.connection), before);
        assert_eq!(upgraded.active_chat().unwrap().0.id, chat_id);
        let key = "d".repeat(32);
        let epoch = upgraded.active_chat().unwrap().1;
        upgraded
            .commit_exchange_for_chat(
                "new request",
                "new answer",
                false,
                &chat_id,
                epoch,
                Some(&key),
            )
            .unwrap();
        assert!(
            upgraded
                .commit_exchange_for_chat(
                    "duplicate",
                    "must roll back",
                    false,
                    &chat_id,
                    epoch,
                    Some(&key),
                )
                .is_err()
        );
        drop(upgraded);
        let reopened = ContextEngine::open_at(&path).unwrap();
        let (stored_chat, exchange) = reopened.committed_turn(&key).unwrap().unwrap();
        assert_eq!(stored_chat, chat_id);
        assert_eq!(exchange.request, "new request");
        assert_eq!(exchange.answer, "new answer");
        assert_eq!(reopened.recent_exchanges().unwrap().len(), 2);
    }

    #[test]
    fn v13_lifecycle_upgrade_preserves_keys_and_rolls_back_on_late_failure() {
        let directory = private_dir();
        let path = directory.path().join("v13.db");
        let mut connection = Connection::open(&path).unwrap();
        create_schema_for_version(&mut connection, LIFECYCLE_PREVIOUS_VERSION).unwrap();
        let payload =
            serde_json::to_string(&ExchangePayload::new("known request", "known answer").unwrap())
                .unwrap();
        connection.execute("INSERT INTO documents(id, kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES (41, 'exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)", [payload]).unwrap();
        connection
            .execute(
                "INSERT INTO document_fts(rowid, request_text) VALUES (41, 'known request')",
                [],
            )
            .unwrap();
        connection.execute("INSERT INTO chat_exchanges(exchange_id, chat_id, turn_key) SELECT 41, active_chat_id, ?1 FROM chat_state WHERE id = 1", ["a".repeat(32)]).unwrap();
        let before = primary_rows(&connection);
        drop(connection);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let original = fs::read(&path).unwrap();
        let mut connection = Connection::open(&path).unwrap();
        assert!(
            upgrade_v13_steps(&mut connection, || Err(io::Error::other(
                "injected late failure"
            )))
            .is_err()
        );
        assert_eq!(
            database_version(&connection).unwrap(),
            LIFECYCLE_PREVIOUS_VERSION
        );
        assert_eq!(primary_rows(&connection), before);
        drop(connection);
        assert_eq!(fs::read(&path).unwrap(), original);
        let upgraded = ContextEngine::open_at(&path).unwrap();
        assert_eq!(database_version(&upgraded.connection).unwrap(), VERSION);
        assert_eq!(primary_rows(&upgraded.connection), before);
        assert_eq!(
            upgraded
                .committed_turn(&"a".repeat(32))
                .unwrap()
                .unwrap()
                .1
                .id,
            41
        );
        assert_eq!(upgraded.transcript_usage().unwrap().retained_turns, 1);
        assert_eq!(upgraded.active_chat().unwrap().0.completeness, "complete");
    }

    #[test]
    fn keyed_turn_survives_legacy_pair_limit_and_overflow_rolls_back() {
        let mut engine = ContextEngine::transient().unwrap();
        let (chat, epoch) = engine.active_chat().unwrap();
        let first_key = "e".repeat(32);
        engine
            .commit_exchange_for_chat("first", "answer", false, &chat.id, epoch, Some(&first_key))
            .unwrap();
        for index in 1..MAX_DOCUMENTS {
            engine
                .commit_exchange(&format!("unkeyed {index}"), "answer", false)
                .unwrap();
        }
        assert_eq!(
            engine
                .commit_exchange("one more", "answer", false)
                .unwrap_err()
                .kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(
            engine
                .committed_turn(&first_key)
                .unwrap()
                .unwrap()
                .1
                .request,
            "first"
        );
        let retained: i64 = engine
            .connection
            .query_row(
                "SELECT count(*) FROM documents WHERE kind = 'exchange'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retained, MAX_DOCUMENTS);

        // A full transcript cannot be trimmed, whether keyed or not. The
        // next commit fails atomically until the owner makes room.
        let mut keyed = ContextEngine::transient().unwrap();
        let (chat, epoch) = keyed.active_chat().unwrap();
        for index in 0..MAX_DOCUMENTS {
            keyed
                .commit_exchange_for_chat(
                    &format!("keyed {index}"),
                    "answer",
                    false,
                    &chat.id,
                    epoch,
                    Some(&format!("{index:032x}")),
                )
                .unwrap();
        }
        assert!(
            keyed
                .commit_exchange_for_chat(
                    "overflow",
                    "answer",
                    false,
                    &chat.id,
                    epoch,
                    Some(&"f".repeat(32))
                )
                .is_err()
        );
        let retained: i64 = keyed
            .connection
            .query_row(
                "SELECT count(*) FROM documents WHERE kind = 'exchange'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retained, MAX_DOCUMENTS);
        assert!(keyed.committed_turn(&"f".repeat(32)).unwrap().is_none());
    }

    #[test]
    fn active_chat_filters_raw_recall_and_saved_memory_controls_shared_corrections() {
        let mut engine = ContextEngine::transient().unwrap();
        let (first, first_epoch) = engine.active_chat().unwrap();
        let raw = engine
            .commit_exchange("violet starlight", "first answer", false)
            .unwrap();
        let corrected = engine
            .commit_exchange("river source", "old answer", false)
            .unwrap();
        engine
            .correct(corrected, 1, "river corrected shared fact")
            .unwrap();
        let tool = engine
            .commit_exchange("tool secret", "tool answer", true)
            .unwrap();
        let second = engine.create_chat("Second").unwrap();
        engine.select_chat(&second.id, first_epoch).unwrap();

        assert!(engine.recent_exchanges().unwrap().is_empty());
        assert!(engine.search_recall("violet", true).unwrap().is_empty());
        assert_eq!(
            engine.search_recall("river corrected", true).unwrap().len(),
            1
        );
        let selected = crate::protocol::ChatTurnRef {
            chat_id: first.id.clone(),
            exchange_id: raw,
            revision: 1,
        };
        let excerpts = engine
            .selected_chat_turns(std::slice::from_ref(&selected))
            .unwrap();
        assert_eq!(excerpts.len(), 1);
        assert!(excerpts[0].request.contains("first answer"));
        let latest = "current request ".repeat(200);
        let baseline = crate::context::agent_context::AgentContext::new()
            .build_snapshot(&latest, &[], true, |_| Ok(true))
            .unwrap();
        let cap = serde_json::to_vec(&baseline).unwrap().len() + 4;
        let trimmed = crate::context::agent_context::AgentContext::new()
            .build_snapshot(&latest, &excerpts, true, |messages| {
                Ok(serde_json::to_vec(messages).unwrap().len() <= cap)
            })
            .unwrap();
        assert_eq!(trimmed.len(), 2);
        assert_eq!(
            serde_json::to_value(&trimmed).unwrap()[1]["content"],
            latest
        );
        assert!(
            ContextEngine::transient()
                .unwrap()
                .selected_chat_turns(std::slice::from_ref(&selected))
                .is_err()
        );
        let stale = crate::protocol::ChatTurnRef {
            revision: 2,
            ..selected.clone()
        };
        assert!(engine.selected_chat_turns(&[stale]).is_err());
        assert!(
            engine
                .selected_chat_turns(&[crate::protocol::ChatTurnRef {
                    chat_id: first.id.clone(),
                    exchange_id: tool,
                    revision: 1,
                }])
                .is_err()
        );
        let epoch = engine.active_chat().unwrap().1;
        engine.set_active_saved_memory(epoch, false).unwrap();
        assert!(
            engine
                .search_recall("river corrected", true)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            engine
                .selected_chat_turns(std::slice::from_ref(&selected))
                .unwrap()
                .len(),
            1
        );
        engine
            .connection
            .execute(
                "UPDATE documents SET expires_at = '2000-01-01T00:00:00.000Z' WHERE id = ?1",
                [raw],
            )
            .unwrap();
        assert!(
            engine
                .selected_chat_turns(std::slice::from_ref(&selected))
                .is_err()
        );
        engine
            .connection
            .execute(
                "UPDATE documents SET expires_at = NULL WHERE id = ?1",
                [raw],
            )
            .unwrap();
        let second_raw = engine
            .commit_exchange("violet in second", "second answer", false)
            .unwrap();
        assert_eq!(
            engine
                .recent_exchanges()
                .unwrap()
                .iter()
                .map(|item| item.id)
                .collect::<Vec<_>>(),
            [second_raw]
        );
        engine.forget(raw).unwrap();
        assert!(engine.selected_chat_turns(&[selected]).is_err());
        let second_epoch = engine.active_chat().unwrap().1;
        engine.select_chat(&first.id, second_epoch).unwrap();
        assert!(
            engine
                .recent_exchanges()
                .unwrap()
                .iter()
                .all(|item| item.id != second_raw)
        );
    }

    #[test]
    fn chat_capacity_clear_archive_and_delete_preserve_survivors() {
        let mut engine = ContextEngine::transient().unwrap();
        engine.configure_transcript_turn_limit(10).unwrap();
        let (first, first_epoch) = engine.active_chat().unwrap();
        let source = engine
            .commit_exchange("amber source", "first", false)
            .unwrap();
        let candidate = DerivedCandidate {
            kind: DerivedKind::Knowledge,
            text: "amber derived claim".into(),
            attribution: Attribution::UncertainInference,
            origin: None,
            sources: vec![(source, 1)],
        };
        let derived = engine
            .commit_consolidation(engine.authority_epoch(), &candidate, None, None)
            .unwrap()
            .unwrap();
        for index in 1..5 {
            engine
                .commit_exchange(&format!("amber {index}"), "answer", false)
                .unwrap();
        }
        let second = engine.create_chat("Second").unwrap();
        let second_epoch = engine.select_chat(&second.id, first_epoch).unwrap();
        let survivor = engine
            .commit_exchange("cobalt survivor", "second", false)
            .unwrap();
        for index in 1..5 {
            engine
                .commit_exchange(&format!("cobalt {index}"), "answer", false)
                .unwrap();
        }
        let before: i64 = engine
            .connection
            .query_row(
                "SELECT count(*) FROM documents WHERE kind = 'exchange'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(before, 10);
        assert_eq!(
            engine
                .commit_exchange("overflow", "not stored", false)
                .unwrap_err()
                .kind(),
            io::ErrorKind::StorageFull
        );
        engine.record_unsaved_gap(&second.id, second_epoch).unwrap();
        assert_eq!(engine.active_chat().unwrap().0.completeness, "incomplete");
        assert_eq!(engine.transcript_usage().unwrap().retained_turns, 10);
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM documents WHERE kind = 'exchange'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            before
        );
        let archived_epoch = engine
            .archive_active_chat(&second.id, second_epoch, true)
            .unwrap();
        assert!(engine.active_chat().unwrap().0.archived);
        assert_eq!(engine.recent_exchanges().unwrap().len(), 5);
        let cleared_epoch = engine
            .clear_active_chat_context(&second.id, archived_epoch)
            .unwrap();
        assert!(engine.recent_exchanges().unwrap().is_empty());
        assert!(engine.inspect_document(survivor).is_ok());

        // A failed descendant deletion rolls back both the replacement
        // selection and every primary and FTS row.
        engine.connection.execute_batch("CREATE TRIGGER reject_chat_delete BEFORE DELETE ON documents BEGIN SELECT RAISE(ABORT, 'blocked'); END").unwrap();
        assert!(
            engine
                .delete_active_chat(&second.id, cleared_epoch)
                .is_err()
        );
        assert_eq!(engine.active_chat().unwrap().0.id, second.id);
        assert!(engine.inspect_document(survivor).is_ok());
        engine
            .connection
            .execute_batch("DROP TRIGGER reject_chat_delete")
            .unwrap();
        let stale_epoch = engine.authority_epoch();
        engine
            .delete_active_chat(&second.id, cleared_epoch)
            .unwrap();
        assert_eq!(engine.active_chat().unwrap().0.id, first.id);
        assert!(engine.inspect_chat(&second.id).unwrap().is_none());
        assert!(engine.inspect_document(survivor).is_err());
        assert!(engine.inspect_document(source).is_ok());
        assert!(engine.inspect_document(derived).is_ok());
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'cobalt'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        assert!(
            engine
                .commit_consolidation(
                    stale_epoch,
                    &DerivedCandidate {
                        kind: DerivedKind::Knowledge,
                        text: "stale cobalt".into(),
                        attribution: Attribution::UncertainInference,
                        origin: None,
                        sources: vec![(survivor, 1)],
                    },
                    None,
                    None
                )
                .is_err()
        );
        let first_epoch = engine.active_chat().unwrap().1;
        engine.delete_active_chat(&first.id, first_epoch).unwrap();
        assert!(engine.inspect_document(source).is_err());
        assert!(engine.inspect_document(derived).is_err());
        assert_eq!(engine.list_chats().unwrap().len(), 1);
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'amber'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM derived_fts WHERE derived_fts MATCH 'amber'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn chat_search_pages_titles_and_only_eligible_turns() {
        let mut engine = ContextEngine::transient().unwrap();
        let (first, epoch) = engine.active_chat().unwrap();
        let turn_key = "a".repeat(32);
        let source = engine
            .commit_exchange_for_chat(
                "orchid marker",
                "garden answer",
                false,
                &first.id,
                epoch,
                Some(&turn_key),
            )
            .unwrap();
        engine
            .commit_exchange("private file quote", "tool answer", true)
            .unwrap();
        for _ in 0..9 {
            engine.create_chat("Twin title").unwrap();
        }
        let (page, next) = engine.chat_page(None, None).unwrap();
        assert_eq!(page.len(), 4);
        let (second_page, end) = engine.chat_page(next.as_deref(), None).unwrap();
        assert_eq!(second_page.len(), 4);
        let (third_page, final_cursor) = engine.chat_page(end.as_deref(), None).unwrap();
        assert_eq!(third_page.len(), 2);
        assert!(final_cursor.is_none());
        assert_eq!(
            engine.chat_page(Some("missing"), None).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        let (matches, _) = engine.chat_page(None, Some("orchid marker")).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].id, first.id);
        assert!(
            engine
                .chat_page(None, Some("private file quote"))
                .unwrap()
                .0
                .is_empty()
        );
        let (turns, _) = engine.chat_turn_page(&first.id, None).unwrap();
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[1].exchange_id, source);
        assert_eq!(turns[1].turn_key.as_deref(), Some(turn_key.as_str()));
        assert!(turns[0].turn_key.is_none());
        engine.delete_active_chat(&first.id, epoch).unwrap();
        assert!(
            engine
                .chat_page(None, Some("orchid marker"))
                .unwrap()
                .0
                .is_empty()
        );
        assert!(engine.chat_turn_page(&first.id, None).is_err());
    }

    #[test]
    fn chat_transcript_pages_reach_oldest_turn_with_complete_text() {
        let mut engine = ContextEngine::transient().unwrap();
        let (chat, _) = engine.active_chat().unwrap();
        let turns = (0..7)
            .map(|index| {
                engine
                    .commit_exchange(
                        &format!("Full user question {index} with a second line\ncontinued"),
                        &format!("Full answer {index} with a second line\ncontinued"),
                        false,
                    )
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let mut before = None;
        let mut seen = Vec::new();
        loop {
            let (page, next) = engine.chat_turn_page(&chat.id, before).unwrap();
            for turn in page {
                let (user, answer) = engine
                    .chat_turn_text(&chat.id, turn.exchange_id, turn.revision)
                    .unwrap();
                assert!(user.contains("\ncontinued"));
                assert!(answer.contains("\ncontinued"));
                seen.push(turn.exchange_id);
            }
            match next {
                Some(cursor) => before = Some(cursor),
                None => break,
            }
        }
        assert_eq!(seen, turns.into_iter().rev().collect::<Vec<_>>());
        let other = engine.create_chat("Other").unwrap();
        let (_, epoch) = engine.active_chat().unwrap();
        engine.select_chat(&other.id, epoch).unwrap();
        assert!(engine.chat_turn_text(&chat.id, seen[0], 1).is_err());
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
        assert!(fs::read(&path).unwrap() == before);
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

    #[test]
    fn correction_chain_rechecks_revision_and_forget_cascades_after_reopen() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let source = engine
            .commit_exchange("nebula was red", "old answer", false)
            .unwrap();
        let old_candidate = engine.search_recall("red", true).unwrap().remove(0);
        let first = engine.correct(source, 1, "nebula is blue").unwrap();
        assert!(
            engine
                .eligible_recall(old_candidate.id, old_candidate.revision, true)
                .unwrap()
                .is_none()
        );
        assert!(engine.search_recall("red", true).unwrap().is_empty());
        let replacement = engine.search_recall("blue", true).unwrap().remove(0);
        assert_eq!(
            (
                replacement.id,
                replacement.revision,
                replacement.source,
                replacement.source_id
            ),
            (first, 2, "user_correction", Some(source))
        );
        assert!(engine.correct(source, 1, "stale").is_err());
        let second = engine.correct(first, 2, "nebula is green").unwrap();
        assert!(engine.eligible_recall(first, 2, true).unwrap().is_none());
        assert!(engine.search_recall("blue", true).unwrap().is_empty());
        assert_eq!(engine.search_recall("green", true).unwrap()[0].revision, 3);
        drop(engine);
        let mut reopened = ContextEngine::open_at(&path).unwrap();
        assert_eq!(reopened.search_recall("green", true).unwrap()[0].id, second);
        reopened.forget(source).unwrap();
        assert!(reopened.search_recall("green", true).unwrap().is_empty());
        assert!(reopened.eligible_recall(second, 3, true).unwrap().is_none());
        drop(reopened);
        assert!(
            ContextEngine::open_at(&path)
                .unwrap()
                .search_recall("green", true)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn correction_failure_rolls_back_and_expiry_does_not_delete_provenance() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("orbit was high", "old", false)
            .unwrap();
        engine.connection.execute_batch("CREATE TRIGGER block_correction BEFORE INSERT ON documents WHEN NEW.kind = 'correction' BEGIN SELECT RAISE(ABORT, 'blocked'); END;").unwrap();
        assert!(engine.correct(source, 1, "orbit is low").is_err());
        assert_eq!(engine.search_recall("high", true).unwrap()[0].id, source);
        engine
            .connection
            .execute_batch("DROP TRIGGER block_correction")
            .unwrap();
        let correction = engine.correct(source, 1, "orbit is low").unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET expires_at = '2020-01-01T00:00:00.000Z' WHERE id = ?1",
                [source],
            )
            .unwrap();
        assert!(
            engine
                .eligible_recall(correction, 2, true)
                .unwrap()
                .is_none()
        );
        let kept: i64 = engine
            .connection
            .query_row(
                "SELECT count(*) FROM documents WHERE id IN (?1, ?2)",
                params![source, correction],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, 2, "expiry retains attributable records");
        engine.connection.execute_batch("CREATE TRIGGER block_forget BEFORE DELETE ON documents BEGIN SELECT RAISE(ABORT, 'blocked'); END;").unwrap();
        assert!(engine.forget(source).is_err());
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM documents WHERE id IN (?1, ?2)",
                    params![source, correction],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            2
        );
    }

    #[test]
    fn correction_count_and_age_limits_are_enforced() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("initial fact", "answer", false)
            .unwrap();
        let mut current = source;
        for revision in 1..=MAX_CORRECTIONS {
            current = engine
                .correct(current, revision, &format!("fact revision {revision}"))
                .unwrap();
        }
        assert!(
            engine
                .correct(current, MAX_CORRECTIONS + 1, "one too many")
                .is_err()
        );
        assert_eq!(engine.search_recall("many", true).unwrap().len(), 0);

        // Expiry hides a correction from recall without claiming that its bytes
        // were forgotten; the next write may reclaim the expired subtree.
        engine
            .connection
            .execute(
                "UPDATE documents SET expires_at = '2020-01-01T00:00:00.000Z' WHERE id = ?1",
                [current],
            )
            .unwrap();
        assert!(engine.search_recall("revision", true).unwrap().is_empty());
        let fresh = engine
            .commit_exchange("unrelated fact", "answer", false)
            .unwrap();
        assert!(engine.correct(fresh, 1, "new fact").is_ok());
        let old_count: i64 = engine
            .connection
            .query_row(
                "SELECT count(*) FROM documents WHERE id = ?1",
                [current],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(old_count, 0);
    }

    #[test]
    fn total_payload_budget_rejects_oversized_seed_without_deleting_rows() {
        let engine = ContextEngine::transient().unwrap();
        let request = format!("r{}", "\0".repeat(MAX_REQUEST_BYTES - 1));
        let answer = format!("a{}", "\0".repeat(MAX_ANSWER_BYTES - 1));
        let payload =
            serde_json::to_string(&ExchangePayload::new(&request, &answer).unwrap()).unwrap();
        let payload_count = (MAX_TOTAL_PAYLOAD_BYTES as usize / payload.len()) + 1;
        for _ in 0..payload_count {
            engine.connection.execute(
                "INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)",
                [&payload],
            ).unwrap();
        }
        let before: i64 = engine
            .connection
            .query_row("SELECT count(*) FROM documents", [], |row| row.get(0))
            .unwrap();
        assert!(check_payload_budget(&engine.connection).is_err());
        let after: i64 = engine
            .connection
            .query_row("SELECT count(*) FROM documents", [], |row| row.get(0))
            .unwrap();
        assert_eq!(after, before);
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM document_fts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn activity_projection_returns_to_named_topic_without_unrelated_history() {
        let mut engine = ContextEngine::transient().unwrap();
        let lighthouse = engine
            .commit_exchange(
                "I need to restore the lighthouse lens",
                "unverified plan",
                false,
            )
            .unwrap();
        let garden = engine
            .commit_exchange("The garden irrigation is broken", "garden answer", false)
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET created_at = '2026-01-01T00:00:00.000Z'",
                [],
            )
            .unwrap();
        let started = std::time::Instant::now();
        let projection = engine
            .project_activity("Back to lighthouse, what is the plan?", true)
            .unwrap();
        eprintln!(
            "P6 isolated activity projection: {} evidence in {:?}",
            projection.evidence.len(),
            started.elapsed()
        );
        assert_eq!(projection.relation, ActivityRelation::Returning);
        assert_eq!(projection.evidence.len(), 1);
        assert_eq!(projection.evidence[0].id, lighthouse);
        assert_eq!(projection.exchanges.len(), 1);
        let assembled = std::time::Instant::now();
        let messages =
            crate::context::agent_context::AgentContext::from_stored(projection.exchanges)
                .with_activity_relation(projection.relation)
                .build_snapshot(
                    "Back to lighthouse, what is the plan?",
                    &projection.evidence,
                    true,
                    |_| Ok(true),
                )
                .unwrap();
        let encoded = serde_json::to_string(&messages).unwrap();
        eprintln!(
            "P6 isolated activity assembly: {} JSON bytes in {:?}",
            encoded.len(),
            assembled.elapsed()
        );
        assert!(!encoded.contains("garden irrigation"));
        assert!(!encoded.contains("garden answer"));
        assert_eq!(
            engine
                .project_activity("What about it?", true)
                .unwrap()
                .relation,
            ActivityRelation::Ambiguous
        );
        let alternatives = engine
            .project_activity("Garden or lighthouse?", true)
            .unwrap();
        assert_eq!(alternatives.relation, ActivityRelation::Continuing);
        assert_eq!(
            alternatives
                .evidence
                .iter()
                .map(|item| item.id)
                .collect::<HashSet<_>>(),
            HashSet::from([garden, lighthouse])
        );
        let new_topic = engine
            .project_activity("Tell me about a new telescope", true)
            .unwrap();
        assert_eq!(new_topic.relation, ActivityRelation::New);
        assert!(new_topic.evidence.is_empty());
    }

    #[test]
    fn activity_projection_routes_old_topic_name_only_to_current_correction() {
        let dir = private_dir();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let source = engine
            .commit_exchange("amber lighthouse deadline", "obsolete", false)
            .unwrap();
        let old_revision = engine.search_recall("lighthouse", true).unwrap().remove(0);
        let correction = engine.correct(source, 1, "The deadline is Friday").unwrap();
        let current = engine.project_activity("Back to lighthouse", true).unwrap();
        assert_eq!(current.evidence.len(), 1);
        assert_eq!(
            (
                current.evidence[0].id,
                current.evidence[0].revision,
                current.evidence[0].source_id
            ),
            (correction, 2, Some(source))
        );
        assert!(!current.evidence[0].request.contains("amber"));
        assert!(
            engine
                .eligible_recall(old_revision.id, old_revision.revision, true)
                .unwrap()
                .is_none()
        );
        assert!(engine.search_recall("amber", true).unwrap().is_empty());
        drop(engine);
        let mut reopened = ContextEngine::open_at(&path).unwrap();
        assert_eq!(
            reopened
                .project_activity("Back to lighthouse", true)
                .unwrap()
                .evidence[0]
                .id,
            correction
        );
        reopened
            .connection
            .execute(
                "UPDATE documents SET expires_at = '2020-01-01T00:00:00.000Z' WHERE id = ?1",
                [source],
            )
            .unwrap();
        assert!(
            reopened
                .project_activity("Back to lighthouse", true)
                .unwrap()
                .evidence
                .is_empty()
        );
        reopened.forget(source).unwrap();
        assert!(
            reopened
                .project_activity("Back to lighthouse", true)
                .unwrap()
                .evidence
                .is_empty()
        );
    }

    #[test]
    fn activity_projection_does_not_survive_a_transient_engine_restart() {
        let mut first = ContextEngine::transient().unwrap();
        first
            .commit_exchange("lighthouse task", "answer", false)
            .unwrap();
        assert_eq!(
            first
                .project_activity("Back to lighthouse", true)
                .unwrap()
                .relation,
            ActivityRelation::Continuing
        );
        drop(first);
        let restarted = ContextEngine::transient().unwrap();
        let projection = restarted
            .project_activity("Back to lighthouse", true)
            .unwrap();
        assert_eq!(projection.relation, ActivityRelation::New);
        assert!(projection.evidence.is_empty());
    }

    #[test]
    fn activity_projection_is_bounded_at_exchange_capacity() {
        let mut engine = ContextEngine::transient().unwrap();
        let transaction = engine.connection.transaction().unwrap();
        for index in 0..MAX_DOCUMENTS {
            let request = format!("lighthouse task {index}");
            let payload =
                serde_json::to_string(&ExchangePayload::new(&request, "answer").unwrap()).unwrap();
            transaction.execute("INSERT INTO documents(kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange', 'normal', 'user_turn', 1, 'active', 0, ?1)", [&payload]).unwrap();
            let id = transaction.last_insert_rowid();
            transaction
                .execute(
                    "INSERT INTO document_fts(rowid, request_text) VALUES (?1, ?2)",
                    params![id, request],
                )
                .unwrap();
            transaction.execute(
                "INSERT INTO chat_exchanges(exchange_id, chat_id) SELECT ?1, active_chat_id FROM chat_state WHERE id = 1",
                [id],
            ).unwrap();
        }
        transaction.commit().unwrap();
        let search_started = std::time::Instant::now();
        let candidates = engine.search_recall("lighthouse", true).unwrap();
        eprintln!(
            "P6 500-document indexed search: {} candidates in {:?}",
            candidates.len(),
            search_started.elapsed()
        );
        let recheck_started = std::time::Instant::now();
        for candidate in &candidates {
            engine
                .eligible_recall(candidate.id, candidate.revision, true)
                .unwrap();
        }
        eprintln!(
            "P6 500-document candidate recheck: {:?}",
            recheck_started.elapsed()
        );
        let started = std::time::Instant::now();
        let projection = engine.project_activity("Back to lighthouse", true).unwrap();
        eprintln!(
            "P6 500-document activity projection: {} evidence in {:?}",
            projection.evidence.len(),
            started.elapsed()
        );
        assert_eq!(projection.relation, ActivityRelation::Continuing);
        assert!(projection.evidence.len() <= MAX_SEARCH_RESULTS);
        assert_eq!(projection.evidence[0].id, MAX_DOCUMENTS);
    }

    #[test]
    fn expired_matches_cannot_fill_the_recall_candidate_window() {
        let mut engine = ContextEngine::transient().unwrap();
        let wanted = engine
            .commit_exchange("lighthouse valid", "answer", false)
            .unwrap();
        for index in 0..70 {
            engine
                .commit_exchange(&format!("lighthouse expired {index}"), "answer", false)
                .unwrap();
        }
        engine
            .connection
            .execute(
                "UPDATE documents SET expires_at = '2020-01-01T00:00:00.000Z' WHERE id != ?1",
                [wanted],
            )
            .unwrap();
        let found = engine.search_recall("lighthouse", true).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, wanted);
    }

    #[test]
    fn activity_projection_uses_id_order_when_timestamps_tie() {
        let mut engine = ContextEngine::transient().unwrap();
        let older = engine
            .commit_exchange("lighthouse task alpha", "answer", false)
            .unwrap();
        let newer = engine
            .commit_exchange("lighthouse task bravo", "answer", false)
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET created_at = '2026-01-01T00:00:00.000Z'",
                [],
            )
            .unwrap();
        let projection = engine.project_activity("Back to lighthouse", true).unwrap();
        assert_eq!(
            projection
                .evidence
                .iter()
                .map(|item| item.id)
                .collect::<Vec<_>>(),
            vec![newer, older]
        );
    }
}

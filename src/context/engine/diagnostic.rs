//! Trusted, compact diagnostic outcomes in the same per-brain SQLite authority.
//! Raw stdout/stderr and model summaries never enter these records.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{
    ContextEngine, RecallEvidence, activity_overlap, activity_terms, check_payload_budget,
    db_error, delete_subtree, input, invalid,
};
use crate::tools::terminal_sandbox::{Diagnostic, PROFILE, SandboxResult};

const MAX_DIAGNOSTICS: i64 = 128;

/// Built only from a completed native sandbox result, never model arguments.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VerifiedDiagnostic {
    version: u8,
    text: String,
    executable: String,
    argv: Vec<String>,
    profile: String,
    exit_code: Option<i32>,
    signal: Option<i32>,
    elapsed_ms: u64,
    truncated: bool,
    root: String,
    root_device: u64,
    root_inode: u64,
}

impl VerifiedDiagnostic {
    pub(crate) fn from_result(
        command: Diagnostic,
        result: &SandboxResult,
        root: &Path,
        identity: (u64, u64),
    ) -> io::Result<Self> {
        let (executable, argv) = command.argv();
        let root = root
            .to_str()
            .ok_or_else(|| input("Diagnostic root is not UTF-8"))?;
        let mut record = Self {
            version: 1,
            text: String::new(),
            executable: executable.into(),
            argv: argv.iter().map(|part| (*part).into()).collect(),
            profile: result.profile.clone(),
            exit_code: result.exit_code,
            signal: result.signal,
            elapsed_ms: result
                .elapsed
                .as_millis()
                .try_into()
                .map_err(|_| input("Diagnostic duration overflow"))?,
            truncated: result.truncated,
            root: root.into(),
            root_device: identity.0,
            root_inode: identity.1,
        };
        record.text = record.summary();
        record.validate()?;
        Ok(record)
    }

    fn summary(&self) -> String {
        let outcome = match (self.exit_code, self.signal) {
            (Some(code), None) => format!("exit {code}"),
            (None, Some(signal)) => format!("signal {signal}"),
            _ => "invalid outcome".into(),
        };
        format!(
            "Verified diagnostic execution: {} {}; {outcome}; output truncated={}; {} ms",
            self.executable,
            self.argv.join(" "),
            self.truncated,
            self.elapsed_ms
        )
    }

    fn validate(&self) -> io::Result<()> {
        let proposed =
            serde_json::json!({"executable":self.executable,"argv":self.argv}).to_string();
        Diagnostic::parse(&proposed).map_err(|_| invalid("Unknown diagnostic command"))?;
        if self.version != 1
            || self.profile != PROFILE
            || self.text != self.summary()
            || self.text.len() > 512
            || self.elapsed_ms > 120_000
            || self.root.len() > 4096
            || !Path::new(&self.root).is_absolute()
            || self.root_device == 0
            || self.root_inode == 0
            || !matches!(
                (self.exit_code, self.signal),
                (Some(0..=255), None) | (None, Some(1..=64))
            )
        {
            return Err(invalid("Invalid verified diagnostic record"));
        }
        Ok(())
    }

    pub(super) fn owner_description(&self) -> (String, String) {
        (
            self.text.clone(),
            format!(
                "{}; root {} ({}:{})",
                self.profile, self.root, self.root_device, self.root_inode
            ),
        )
    }
}

pub(super) fn parse(encoded: &str) -> io::Result<VerifiedDiagnostic> {
    let record: VerifiedDiagnostic =
        serde_json::from_str(encoded).map_err(|_| invalid("Invalid diagnostic payload"))?;
    record.validate()?;
    Ok(record)
}

impl ContextEngine {
    /// Save only the native command/profile/outcome after a complete, current
    /// project turn. This record cannot masquerade as user-authored dialogue.
    pub(crate) fn record_diagnostic(&mut self, record: &VerifiedDiagnostic) -> io::Result<i64> {
        self.ensure_private()?;
        record.validate()?;
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let encoded = serde_json::to_string(record).map_err(io::Error::other)?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        transaction.execute(
            "INSERT INTO documents (kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('diagnostic', 'normal', 'sandbox_diagnostic', 1, 'active', 1, ?1)",
            [encoded],
        ).map_err(db_error)?;
        let id = transaction.last_insert_rowid();
        let mut older = transaction.prepare("SELECT id FROM documents WHERE kind = 'diagnostic' ORDER BY id DESC LIMIT -1 OFFSET ?1").map_err(db_error)?;
        let old_ids = older
            .query_map([MAX_DIAGNOSTICS], |row| row.get::<_, i64>(0))
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(older);
        for old in old_ids {
            delete_subtree(&transaction, old)?;
        }
        check_payload_budget(&transaction)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(id)
    }

    /// Return at most two topic-matched verified outcomes from this physical
    /// brain. The text describes execution only; it never asserts mastery.
    pub(crate) fn diagnostic_recall(
        &self,
        prompt: &str,
        root: &Path,
        identity: (u64, u64),
    ) -> io::Result<Vec<RecallEvidence>> {
        self.ensure_private()?;
        let (terms, ambiguous) = activity_terms(prompt);
        if ambiguous || terms.is_empty() {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT id, revision, created_at, payload FROM documents WHERE kind = 'diagnostic' AND source = 'sandbox_diagnostic' AND lifecycle = 'active' AND id > (SELECT clear_cutoff FROM context_meta WHERE id = 1) ORDER BY id DESC LIMIT ?1"
        ).map_err(db_error)?;
        let rows = statement
            .query_map([MAX_DIAGNOSTICS], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(db_error)?;
        let mut ranked = Vec::new();
        for row in rows {
            let (id, revision, created_at, encoded) = row.map_err(db_error)?;
            let record = parse(&encoded)?;
            // A re-registered project can keep its brain while its source
            // directory changes. Older runs remain inspectable, but they
            // must not be presented as evidence for the new source tree.
            if Path::new(&record.root) != root
                || (record.root_device, record.root_inode) != identity
            {
                continue;
            }
            let score = activity_overlap(&record.text, &terms);
            if score > 0 {
                ranked.push((
                    score,
                    RecallEvidence {
                        id,
                        revision,
                        created_at,
                        request: record.text,
                        tool_backed: false,
                        source: "sandbox_diagnostic",
                        source_id: None,
                        source_revision: None,
                        sources: Vec::new(),
                        kind: "diagnostic",
                        uncertainty: "verified_execution_only",
                        scope: "normal".into(),
                        source_reference: None,
                        screen_roots: Vec::new(),
                    },
                ));
            }
        }
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.id.cmp(&a.1.id)));
        Ok(ranked.into_iter().take(2).map(|(_, item)| item).collect())
    }
}

pub(super) fn validate_collection(connection: &rusqlite::Connection) -> io::Result<()> {
    let count: i64 = connection
        .query_row(
            "SELECT count(*) FROM documents WHERE kind = 'diagnostic'",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    if count > MAX_DIAGNOSTICS {
        return Err(invalid("Diagnostic retention limit exceeded"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    use super::*;

    fn outcome(root: &Path, identity: (u64, u64)) -> VerifiedDiagnostic {
        VerifiedDiagnostic::from_result(
            Diagnostic::CargoTestLocked,
            &SandboxResult {
                operation_id: 7,
                profile: PROFILE.into(),
                exit_code: Some(0),
                signal: None,
                stdout: b"private source and test output".to_vec(),
                stderr: b"private error output".to_vec(),
                truncated: false,
                elapsed: Duration::from_millis(31),
            },
            root,
            identity,
        )
        .unwrap()
    }

    #[test]
    fn outcome_is_inspectable_recallable_and_forgettable_without_raw_output() {
        let mut engine = ContextEngine::transient().unwrap();
        let root = Path::new("/tmp/mentor-source");
        let id = engine.record_diagnostic(&outcome(root, (1, 2))).unwrap();

        let inspected = engine.inspect_document(id).unwrap();
        assert_eq!(inspected.kind, "diagnostic");
        assert_eq!(inspected.source, "sandbox_diagnostic");
        assert_eq!(inspected.uncertainty, "verified_execution_only");
        assert!(inspected.text.contains("cargo test --locked --offline"));
        assert!(!inspected.text.contains("private source"));
        assert!(inspected.answer.is_empty());
        assert_eq!(engine.owner_search("cargo").unwrap().len(), 1);
        assert_eq!(
            engine
                .diagnostic_recall("cargo tests", root, (1, 2))
                .unwrap()
                .len(),
            1
        );
        assert!(
            engine
                .diagnostic_recall("cargo tests", root, (1, 3))
                .unwrap()
                .is_empty()
        );
        assert!(
            engine
                .diagnostic_recall("cargo tests", Path::new("/tmp/new-source"), (1, 2))
                .unwrap()
                .is_empty()
        );
        assert!(engine.recent_exchanges().unwrap().is_empty());

        engine.forget(id).unwrap();
        assert!(
            engine
                .diagnostic_recall("cargo tests", root, (1, 2))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn retention_keeps_only_latest_128_outcomes() {
        let mut engine = ContextEngine::transient().unwrap();
        let record = outcome(Path::new("/tmp/mentor-source"), (1, 2));
        let first = engine.record_diagnostic(&record).unwrap();
        for _ in 0..MAX_DIAGNOSTICS {
            engine.record_diagnostic(&record).unwrap();
        }
        assert!(engine.inspect_document(first).is_err());
        let count: i64 = engine
            .connection
            .query_row(
                "SELECT count(*) FROM documents WHERE kind = 'diagnostic'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, MAX_DIAGNOSTICS);
    }

    #[test]
    fn modified_native_outcome_is_rejected_on_reopen() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::set_permissions(temp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = temp.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let id = engine
            .record_diagnostic(&outcome(Path::new("/tmp/mentor-source"), (1, 2)))
            .unwrap();
        drop(engine);
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute(
            "UPDATE documents SET payload = json_set(payload, '$.text', 'unverified mastery') WHERE id = ?1",
            [id],
        ).unwrap();
        drop(connection);
        assert!(ContextEngine::open_existing_at(&path).is_err());
        let encoded: String = rusqlite::Connection::open(&path)
            .unwrap()
            .query_row("SELECT payload FROM documents WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .unwrap();
        assert!(encoded.contains("unverified mastery"));
    }
}

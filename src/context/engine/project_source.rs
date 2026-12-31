//! Metadata-only documentation provenance in a selected project's brain.
//! Source text stays in bounded request RAM; a source row identifies the exact
//! complete file revision from which a later derived claim may be admitted.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    ContextEngine, check_payload_budget, db_error, delete_subtree, input, invalid, now_utc,
};
use crate::projects::{docs, selection::RootGrant};

const MAX_SOURCES: i64 = 256;
const MAX_ACTIVE: i64 = 12;

/// A source fingerprint is meaningful only for an entire eligible document.
/// An unavailable or truncated row is inspectable but never authorizes recall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectSource {
    version: u8,
    project_id: String,
    root: String,
    root_device: u64,
    root_inode: u64,
    pub(super) relative_path: String,
    fingerprint: Option<String>,
    pub(super) observed_at: String,
    size: u64,
    truncated: bool,
    available: bool,
    /// An unchanged source never re-learns after its fact is forgotten.
    #[serde(default)]
    processed: bool,
    /// Retain a minimal source fingerprint after owner-forgetting so the
    /// unchanged file cannot silently recreate its deleted claims.
    #[serde(default)]
    pub(super) forgotten: bool,
}

pub(super) fn parse(encoded: &str) -> io::Result<ProjectSource> {
    serde_json::from_str(encoded).map_err(|_| invalid("Invalid project source payload"))
}

fn valid_time(connection: &Connection, value: &str) -> io::Result<bool> {
    if value.len() != 24 || !value.ends_with('Z') {
        return Ok(false);
    }
    let canonical: Option<String> = connection
        .query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1)",
            [value],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    Ok(canonical.as_deref() == Some(value))
}

// Keep the database columns explicit at this validation boundary so a new
// column cannot silently bypass source-specific checks.
#[allow(clippy::too_many_arguments)]
pub(super) fn validate_document(
    connection: &Connection,
    id: i64,
    scope: &str,
    source: &str,
    revision: i64,
    lifecycle: &str,
    tool_backed: i64,
    encoded: &str,
    created_at: &str,
    updated_at: &str,
    expires_at: &Option<String>,
) -> io::Result<()> {
    let item = parse(encoded)?;
    if id <= 0
        || scope != "normal"
        || source != "project_document"
        || revision <= 0
        || !matches!(lifecycle, "active" | "superseded")
        || tool_backed != 0
        || expires_at.is_some()
        || item.version != 1
        || !crate::projects::valid_id(&item.project_id)
        || item.root.len() > 512
        || !Path::new(&item.root).is_absolute()
        || item.root.chars().any(char::is_control)
        || item.root_device == 0
        || item.root_inode == 0
        || !docs::eligible_path(&item.relative_path)
        || !valid_time(connection, created_at)?
        || !valid_time(connection, updated_at)?
        || !valid_time(connection, &item.observed_at)?
        || item.observed_at.as_str() > updated_at
        || item.observed_at > now_utc(connection)?
        || (item.available && !item.truncated && item.size > docs::MAX_FILE_BYTES as u64)
        || (item.available && item.truncated && item.size <= docs::MAX_FILE_BYTES as u64)
        || (item.available && !item.truncated && item.fingerprint.is_none())
        || (!item.available && (item.fingerprint.is_some() || item.size != 0 || item.truncated))
        || (item.truncated && item.fingerprint.is_some())
        || (item.processed && (!item.available || item.truncated))
        || (item.forgotten && !item.processed)
        || item.fingerprint.as_ref().is_some_and(|value| {
            value.len() != 64
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        })
    {
        return Err(invalid("Invalid project source document"));
    }
    Ok(())
}

pub(super) fn validate_collection(connection: &Connection) -> io::Result<()> {
    let total: i64 = connection
        .query_row(
            "SELECT count(*) FROM documents WHERE kind = 'project_source'",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    let active: i64 = connection
        .query_row(
            "SELECT count(*) FROM documents WHERE kind = 'project_source' AND lifecycle = 'active'",
            [],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    let duplicate: i64 = connection
        .query_row("SELECT count(*) FROM (SELECT json_extract(payload, '$.project_id'), json_extract(payload, '$.relative_path') FROM documents WHERE kind = 'project_source' AND lifecycle = 'active' GROUP BY 1, 2 HAVING count(*) > 1)", [], |row| row.get(0))
        .map_err(db_error)?;
    let forgotten_edges: i64 = connection.query_row(
        "SELECT count(*) FROM documents s JOIN derived_edges e ON e.parent_id = s.id WHERE s.kind = 'project_source' AND json_extract(s.payload, '$.forgotten') = 1",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    if total > MAX_SOURCES || active > MAX_ACTIVE || duplicate != 0 || forgotten_edges != 0 {
        return Err(invalid(
            "Project source collection exceeds bound or has duplicates",
        ));
    }
    if total != 0 {
        // A source row can exist only in its own physical project brain. The
        // general database and any other project's file reject it on reopen.
        let database: String = connection
            .query_row("PRAGMA database_list", [], |row| row.get(2))
            .map_err(db_error)?;
        let path = Path::new(&database);
        let project_id = path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str());
        let in_projects = path.file_name().is_some_and(|name| name == "memory.db")
            && path
                .parent()
                .and_then(|parent| parent.parent())
                .and_then(|parent| parent.file_name())
                .is_some_and(|name| name == "projects");
        let wrong_brain: i64 = connection
            .query_row("SELECT count(*) FROM documents WHERE kind = 'project_source' AND json_extract(payload, '$.project_id') != ?1", [project_id.unwrap_or("")], |row| row.get(0))
            .map_err(db_error)?;
        if !in_projects || wrong_brain != 0 {
            return Err(invalid(
                "Project source is outside its selected project brain",
            ));
        }
    }
    Ok(())
}

fn observed(root: &RootGrant, project_id: &str, path: &str) -> io::Result<ProjectSource> {
    if !crate::projects::valid_id(project_id) || !docs::eligible_path(path) {
        return Err(input("Invalid project source identity"));
    }
    root.check_current()?;
    let (root_device, root_inode) = root.identity()?;
    let root_path = root
        .root
        .to_str()
        .ok_or_else(|| input("Project root is not UTF-8"))?;
    let mut item = ProjectSource {
        version: 1,
        project_id: project_id.into(),
        root: root_path.into(),
        root_device,
        root_inode,
        relative_path: path.into(),
        fingerprint: None,
        observed_at: String::new(),
        size: 0,
        truncated: false,
        available: false,
        processed: false,
        forgotten: false,
    };
    match docs::read_document(
        root,
        path,
        docs::MAX_FILE_BYTES,
        Instant::now() + Duration::from_secs(5),
    ) {
        Ok(document) => {
            item.size = document.size;
            item.truncated = document.truncated;
            item.available = true;
            if !document.truncated {
                item.fingerprint =
                    Some(format!("{:x}", Sha256::digest(document.excerpt.as_bytes())));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    root.check_current()?;
    Ok(item)
}

fn same_content(left: &ProjectSource, right: &ProjectSource) -> bool {
    left.project_id == right.project_id
        && left.root == right.root
        && left.root_device == right.root_device
        && left.root_inode == right.root_inode
        && left.relative_path == right.relative_path
        && left.fingerprint == right.fingerprint
        && left.size == right.size
        && left.truncated == right.truncated
        && left.available == right.available
}

/// Supersede a source and its derived descendants together. User-authored
/// exchanges and unrelated correction chains are never touched.
fn supersede(connection: &Connection, source_id: i64) -> io::Result<()> {
    let mut query = connection.prepare(
        "WITH RECURSIVE descendants(id) AS (SELECT ?1 UNION SELECT e.child_id FROM derived_edges e JOIN descendants p ON e.parent_id = p.id) SELECT id FROM descendants",
    ).map_err(db_error)?;
    let ids = query
        .query_map([source_id], |row| row.get::<_, i64>(0))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    drop(query);
    for id in ids {
        connection.execute("UPDATE documents SET lifecycle = 'superseded', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1", [id]).map_err(db_error)?;
        connection
            .execute("DELETE FROM derived_fts WHERE rowid = ?1", [id])
            .map_err(db_error)?;
    }
    Ok(())
}

impl ContextEngine {
    pub(crate) fn project_source_matches(
        &self,
        source: (i64, i64),
        excerpt: &str,
    ) -> io::Result<bool> {
        matches_excerpt(&self.connection, source.0, source.1, excerpt)
    }

    pub(crate) fn project_source_pending(
        &self,
        source: (i64, i64),
        excerpt: &str,
    ) -> io::Result<bool> {
        Ok(pending(&self.connection, source.0, source.1)?
            && matches_excerpt(&self.connection, source.0, source.1, excerpt)?)
    }

    /// Re-read a complete file before publishing a source revision. A changed
    /// revision invalidates old facts in the same transaction as its metadata.
    // Boundary 04 connects selection refresh after its expanded confirmation.
    #[allow(dead_code)]
    pub(crate) fn sync_project_document(
        &mut self,
        root: &RootGrant,
        project_id: &str,
        path: &str,
    ) -> io::Result<Option<(i64, i64)>> {
        self.ensure_private()?;
        let mut candidate = observed(root, project_id, path)?;
        let current: Option<(i64, i64, String)> = self.connection.query_row(
            "SELECT id, revision, payload FROM documents WHERE kind = 'project_source' AND lifecycle = 'active' AND json_extract(payload, '$.project_id') = ?1 AND json_extract(payload, '$.relative_path') = ?2",
            params![project_id, path], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).optional().map_err(db_error)?;
        if let Some((id, revision, encoded)) = &current {
            let stored = parse(encoded)?;
            if same_content(&stored, &candidate) {
                return Ok((candidate.fingerprint.is_some() && !stored.forgotten)
                    .then_some((*id, *revision)));
            }
        }
        // A second secure read detects replacements during source preparation.
        let checked = observed(root, project_id, path)?;
        if !same_content(&candidate, &checked) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Project document changed before commit",
            ));
        }
        root.check_current()?;
        let latest: i64 = self.connection.query_row(
            "SELECT coalesce(max(revision), 0) FROM documents WHERE kind = 'project_source' AND json_extract(payload, '$.project_id') = ?1 AND json_extract(payload, '$.relative_path') = ?2",
            params![project_id, path], |row| row.get(0),
        ).map_err(db_error)?;
        let next_revision = latest
            .checked_add(1)
            .ok_or_else(|| invalid("Project source revision exhausted"))?;
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| invalid("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        if let Some((id, _, _)) = current {
            supersede(&transaction, id)?;
        }
        candidate.observed_at = now_utc(&transaction)?;
        let encoded = serde_json::to_string(&candidate).map_err(io::Error::other)?;
        transaction.execute(
            "INSERT INTO documents(kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('project_source', 'normal', 'project_document', ?1, 'active', 0, ?2)",
            params![next_revision, encoded],
        ).map_err(db_error)?;
        let id = transaction.last_insert_rowid();
        // Only orphaned old source revisions may be pruned. A row still cited
        // by a fact remains available for owner inspection.
        transaction.execute(
            "DELETE FROM documents WHERE id IN (SELECT id FROM documents WHERE kind = 'project_source' AND lifecycle = 'superseded' AND NOT EXISTS(SELECT 1 FROM derived_edges WHERE parent_id = documents.id) ORDER BY id DESC LIMIT -1 OFFSET ?1)",
            [MAX_SOURCES - MAX_ACTIVE],
        ).map_err(db_error)?;
        validate_collection(&transaction)?;
        check_payload_budget(&transaction)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(candidate.fingerprint.as_ref().map(|_| (id, next_revision)))
    }

    /// Before project prompt assembly, invalidate every active source whose
    /// root or complete file bytes no longer match its admitted revision.
    pub(crate) fn recheck_project_sources(&mut self, root: &RootGrant) -> io::Result<()> {
        self.ensure_private()?;
        root.check_current()?;
        let mut statement = self.connection.prepare(
            "SELECT id, payload FROM documents WHERE kind = 'project_source' AND lifecycle = 'active' ORDER BY id",
        ).map_err(db_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(statement);
        for (id, encoded) in rows {
            let stored = parse(&encoded)?;
            let fresh = observed(root, &stored.project_id, &stored.relative_path);
            let unchanged = fresh
                .as_ref()
                .is_ok_and(|value| same_content(&stored, value));
            if !unchanged {
                let next_epoch = self
                    .authority_epoch
                    .checked_add(1)
                    .ok_or_else(|| invalid("Context epoch exhausted"))?;
                let transaction = self.connection.transaction().map_err(db_error)?;
                supersede(&transaction, id)?;
                transaction.commit().map_err(db_error)?;
                self.authority_epoch = next_epoch;
            }
            // A missing, swapped or unreadable file is stale. Root identity is
            // checked separately so a replaced grant still fails the request.
            let _ = fresh;
        }
        root.check_current()
    }
}

pub(super) fn pending(connection: &Connection, source_id: i64, revision: i64) -> io::Result<bool> {
    let row: Option<(i64, String, String)> = connection.query_row(
        "SELECT revision, lifecycle, payload FROM documents WHERE id = ?1 AND kind = 'project_source'",
        [source_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).optional().map_err(db_error)?;
    Ok(row.is_some_and(|(actual, lifecycle, encoded)| {
        actual == revision
            && lifecycle == "active"
            && parse(&encoded).is_ok_and(|source| {
                !source.processed && !source.forgotten && source.available && !source.truncated
            })
    }))
}

pub(super) fn mark_processed(
    connection: &Connection,
    source_id: i64,
    revision: i64,
) -> io::Result<()> {
    let encoded: String = connection.query_row(
        "SELECT payload FROM documents WHERE id = ?1 AND kind = 'project_source' AND revision = ?2 AND lifecycle = 'active'",
        params![source_id, revision], |row| row.get(0),
    ).map_err(db_error)?;
    let mut source = parse(&encoded)?;
    if !source.available || source.truncated {
        return Err(input("Project source is not complete"));
    }
    source.processed = true;
    connection.execute(
        "UPDATE documents SET payload = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
        params![serde_json::to_string(&source).map_err(io::Error::other)?, source_id],
    ).map_err(db_error)?;
    Ok(())
}

/// Remove only claims descended from this source. Retaining a fingerprinted
/// tombstone is necessary to honor the forget decision across daemon restarts.
pub(super) fn forget_lineage(connection: &Connection, id: i64) -> io::Result<()> {
    let encoded: String = connection.query_row(
        "SELECT payload FROM documents WHERE id = ?1 AND kind = 'project_source' AND lifecycle = 'active'",
        [id], |row| row.get(0),
    ).map_err(db_error)?;
    let mut source = parse(&encoded)?;
    if !source.available || source.truncated {
        return delete_subtree(connection, id);
    }
    let mut statement = connection
        .prepare("SELECT child_id FROM derived_edges WHERE parent_id = ?1 ORDER BY child_id")
        .map_err(db_error)?;
    let children = statement
        .query_map([id], |row| row.get::<_, i64>(0))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    drop(statement);
    for child in children {
        delete_subtree(connection, child)?;
    }
    source.processed = true;
    source.forgotten = true;
    connection.execute(
        "UPDATE documents SET payload = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
        params![serde_json::to_string(&source).map_err(io::Error::other)?, id],
    ).map_err(db_error)?;
    Ok(())
}

pub(crate) fn matches_excerpt(
    connection: &Connection,
    source_id: i64,
    revision: i64,
    excerpt: &str,
) -> io::Result<bool> {
    let encoded: Option<String> = connection.query_row(
        "SELECT payload FROM documents WHERE id = ?1 AND kind = 'project_source' AND revision = ?2 AND lifecycle = 'active'",
        params![source_id, revision], |row| row.get(0),
    ).optional().map_err(db_error)?;
    Ok(encoded.is_some_and(|value| {
        parse(&value).is_ok_and(|source| {
            !source.forgotten
                && source.fingerprint.as_deref()
                    == Some(format!("{:x}", Sha256::digest(excerpt.as_bytes())).as_str())
        })
    }))
}

pub(super) fn citation(
    connection: &Connection,
    source_id: i64,
    line: Option<u32>,
) -> io::Result<Option<String>> {
    let row: Option<(String, String)> = connection
        .query_row(
            "SELECT kind, payload FROM documents WHERE id = ?1",
            [source_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(db_error)?;
    let Some((kind, encoded)) = row else {
        return Ok(None);
    };
    if kind != "project_source" {
        return Ok(None);
    }
    let source = parse(&encoded)?;
    let location = line.map_or_else(
        || source.relative_path.clone(),
        |line| format!("{}:{line}", source.relative_path),
    );
    let fingerprint = source.fingerprint.as_deref().unwrap_or("unavailable");
    let age_hours: i64 = connection
        .query_row(
            "SELECT max(0, cast((julianday('now') - julianday(?1)) * 24 AS INTEGER))",
            [&source.observed_at],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    Ok(Some(format!(
        "{location} observed={} age={}h sha256={fingerprint}",
        source.observed_at, age_hours
    )))
}

pub(super) fn eligible(connection: &Connection, encoded: &str) -> io::Result<bool> {
    let source = parse(encoded)?;
    let root = Path::new(&source.root);
    // File freshness is checked by the caller before recall. This structural
    // gate also rejects unavailable and prefix-only source records.
    Ok(!source.forgotten
        && source.available
        && !source.truncated
        && source.fingerprint.is_some()
        && root.is_absolute()
        && valid_time(connection, &source.observed_at)?)
}

/// Reopen the stored path under the same pinned grant immediately before a
/// fact transaction commits. A caller rolls back if replacement is observed.
pub(super) fn current_source(
    connection: &Connection,
    root: &RootGrant,
    id: i64,
    revision: i64,
) -> io::Result<bool> {
    let row: Option<(i64, String, String)> = connection.query_row(
        "SELECT revision, lifecycle, payload FROM documents WHERE id = ?1 AND kind = 'project_source'",
        [id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).optional().map_err(db_error)?;
    let Some((actual_revision, lifecycle, encoded)) = row else {
        return Ok(false);
    };
    if actual_revision != revision || lifecycle != "active" {
        return Ok(false);
    }
    let stored = parse(&encoded)?;
    if stored.forgotten || !stored.available || stored.truncated {
        return Ok(false);
    }
    Ok(observed(root, &stored.project_id, &stored.relative_path)
        .is_ok_and(|fresh| same_content(&stored, &fresh)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::engine::ContextEngine;
    use crate::projects::{Registry, selection::BrainRouter};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::{Arc, Mutex};

    fn project() -> (tempfile::TempDir, Arc<BrainRouter>, String) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        fs::create_dir(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(home.join("dope-agent"));
        let item = registry.create_existing("A", &root).unwrap();
        let router =
            BrainRouter::new(Arc::new(Mutex::new(ContextEngine::transient().unwrap()))).unwrap();
        router.select_project(&registry, &item.id).unwrap();
        (temp, router, item.id)
    }

    #[test]
    fn unchanged_changed_missing_and_forget_control_prompt_recall() {
        let (temp, router, project_id) = project();
        let root_path = temp.path().join("source");
        fs::write(root_path.join("README.md"), "amber architecture").unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        let first = engine
            .sync_project_document(root, &project_id, "README.md")
            .unwrap()
            .unwrap();
        assert_eq!(
            engine
                .sync_project_document(root, &project_id, "README.md")
                .unwrap(),
            Some(first)
        );
        let epoch = engine.authority_epoch();
        let fact = engine
            .commit_project_fact(root, epoch, first, "amber architecture has one daemon")
            .unwrap();
        assert_eq!(
            engine.derived_recall("amber architecture", None).unwrap()[0].id,
            fact
        );
        fs::write(root_path.join("README.md"), "blue architecture").unwrap();
        engine.recheck_project_sources(root).unwrap();
        assert!(
            engine
                .derived_recall("amber architecture", None)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            engine.inspect_document(fact).unwrap().lifecycle,
            "superseded"
        );
        let second = engine
            .sync_project_document(root, &project_id, "README.md")
            .unwrap()
            .unwrap();
        assert_ne!(first, second);
        let epoch = engine.authority_epoch();
        let second_fact = engine
            .commit_project_fact(root, epoch, second, "blue architecture has two daemons")
            .unwrap();
        fs::remove_file(root_path.join("README.md")).unwrap();
        engine.recheck_project_sources(root).unwrap();
        assert!(
            engine
                .derived_recall("blue architecture", None)
                .unwrap()
                .is_empty()
        );
        engine.forget(second.0).unwrap();
        assert!(engine.inspect_document(second_fact).is_err());
        assert!(engine.inspect_document(fact).is_ok());
    }

    #[test]
    fn source_forget_removes_facts_and_suppresses_unchanged_relearning() {
        let (temp, router, project_id) = project();
        let path = temp.path().join("source/README.md");
        fs::write(&path, "architecture uses one worker").unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        let source = engine
            .sync_project_document(root, &project_id, "README.md")
            .unwrap()
            .unwrap();
        let epoch = engine.authority_epoch();
        let fact = engine
            .commit_project_fact(root, epoch, source, "architecture uses one worker")
            .unwrap();
        engine.forget_if_revision(source.0, source.1).unwrap();
        assert!(engine.inspect_document(fact).is_err());
        assert!(
            engine
                .inspect_document(source.0)
                .unwrap()
                .provenance
                .contains("fingerprint retained")
        );
        assert_eq!(
            engine
                .sync_project_document(root, &project_id, "README.md")
                .unwrap(),
            None
        );
        assert!(
            engine
                .derived_recall("architecture worker", None)
                .unwrap()
                .is_empty()
        );
        assert!(engine.forget_if_revision(source.0, source.1 + 1).is_err());
        let database = temp
            .path()
            .join("home/dope-agent/projects")
            .join(&project_id)
            .join("memory.db");
        let reopened = ContextEngine::open_existing_at(&database).unwrap();
        assert!(
            reopened
                .inspect_document(source.0)
                .unwrap()
                .provenance
                .contains("fingerprint retained")
        );
        assert!(reopened.project_fact_previews().unwrap().is_empty());
        drop(reopened);
        fs::write(&path, "architecture uses two workers").unwrap();
        assert!(
            engine
                .sync_project_document(root, &project_id, "README.md")
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn same_named_docs_stay_in_their_own_brains_and_indexes() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        fs::create_dir(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(home.join("dope-agent"));
        let a_root = temp.path().join("a");
        let b_root = temp.path().join("b");
        for root in [&a_root, &b_root] {
            fs::create_dir(root).unwrap();
            fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::write(a_root.join("README.md"), "alpha adapter architecture").unwrap();
        fs::write(b_root.join("README.md"), "beta pipeline architecture").unwrap();
        let a = registry.create_existing("A", &a_root).unwrap();
        let b = registry.create_existing("B", &b_root).unwrap();
        let router =
            BrainRouter::new(Arc::new(Mutex::new(ContextEngine::transient().unwrap()))).unwrap();

        router.select_project(&registry, &a.id).unwrap();
        let lease = router.admit().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        let source = engine
            .sync_project_document(lease.root_grant.as_ref().unwrap(), &a.id, "README.md")
            .unwrap()
            .unwrap();
        let a_epoch = engine.authority_epoch();
        let a_fact = engine
            .commit_project_fact(
                lease.root_grant.as_ref().unwrap(),
                a_epoch,
                source,
                "Architecture uses alpha adapter",
            )
            .unwrap();
        drop(engine);
        drop(lease);

        router.select_project(&registry, &b.id).unwrap();
        let lease = router.admit().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        let source = engine
            .sync_project_document(lease.root_grant.as_ref().unwrap(), &b.id, "README.md")
            .unwrap()
            .unwrap();
        let b_epoch = engine.authority_epoch();
        let b_fact = engine
            .commit_project_fact(
                lease.root_grant.as_ref().unwrap(),
                b_epoch,
                source,
                "Architecture uses beta pipeline",
            )
            .unwrap();
        assert_eq!(
            engine.derived_recall("beta pipeline", None).unwrap()[0].id,
            b_fact
        );
        assert!(
            engine
                .derived_recall("alpha adapter", None)
                .unwrap()
                .is_empty()
        );
        drop(engine);
        drop(lease);

        router.select_general().unwrap();
        let general = router.admit().unwrap();
        assert!(
            general
                .engine
                .lock()
                .unwrap()
                .derived_recall("architecture", None)
                .unwrap()
                .is_empty()
        );
        drop(general);

        router.select_project(&registry, &a.id).unwrap();
        let lease = router.admit().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        assert_eq!(
            engine.derived_recall("alpha adapter", None).unwrap()[0].id,
            a_fact
        );
        assert!(
            engine
                .derived_recall("beta pipeline", None)
                .unwrap()
                .is_empty()
        );
        fs::write(a_root.join("README.md"), "gamma architecture").unwrap();
        engine
            .recheck_project_sources(lease.root_grant.as_ref().unwrap())
            .unwrap();
        assert!(
            engine
                .derived_recall("alpha adapter", None)
                .unwrap()
                .is_empty()
        );
        drop(engine);
        drop(lease);

        router.select_project(&registry, &b.id).unwrap();
        let lease = router.admit().unwrap();
        assert_eq!(
            lease
                .engine
                .lock()
                .unwrap()
                .derived_recall("beta pipeline", None)
                .unwrap()[0]
                .id,
            b_fact
        );
    }

    #[test]
    fn truncated_symlink_and_root_swap_cannot_authorize_a_fact() {
        let (temp, router, project_id) = project();
        let root_path = temp.path().join("source");
        fs::write(
            root_path.join("README.md"),
            "x".repeat(docs::MAX_FILE_BYTES + 1),
        )
        .unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        assert!(
            engine
                .sync_project_document(root, &project_id, "README.md")
                .unwrap()
                .is_none()
        );
        fs::remove_file(root_path.join("README.md")).unwrap();
        symlink(temp.path().join("outside.md"), root_path.join("README.md")).unwrap();
        fs::write(temp.path().join("outside.md"), "outside secret").unwrap();
        assert!(
            engine
                .sync_project_document(root, &project_id, "README.md")
                .is_err()
        );
        engine.recheck_project_sources(root).unwrap();
        fs::rename(&root_path, temp.path().join("moved")).unwrap();
        fs::create_dir(&root_path).unwrap();
        assert!(
            engine
                .sync_project_document(root, &project_id, "README.md")
                .is_err()
        );
    }

    #[test]
    fn restart_preserves_source_metadata_without_document_body() {
        let (temp, router, project_id) = project();
        let root_path = temp.path().join("source");
        fs::write(root_path.join("README.md"), "private fixture body").unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let engine_path = temp
            .path()
            .join("home/dope-agent/projects")
            .join(&project_id)
            .join("memory.db");
        let mut engine = lease.engine.lock().unwrap();
        let source = engine
            .sync_project_document(root, &project_id, "README.md")
            .unwrap()
            .unwrap();
        let epoch = engine.authority_epoch();
        engine
            .commit_project_fact(root, epoch, source, "fixture architecture")
            .unwrap();
        validate_collection(&engine.connection).unwrap();
        drop(engine);
        drop(lease);
        drop(router);
        let reopened = ContextEngine::open_existing_at(&engine_path).unwrap();
        assert_eq!(
            reopened
                .derived_recall("fixture architecture", None)
                .unwrap()
                .len(),
            1
        );
        let bytes = fs::read(&engine_path).unwrap();
        assert!(
            !bytes
                .windows("private fixture body".len())
                .any(|part| part == b"private fixture body")
        );
    }

    #[test]
    fn relink_retires_old_root_facts_before_selection_is_published() {
        let (temp, router, project_id) = project();
        let old_root = temp.path().join("source");
        fs::write(old_root.join("README.md"), "old architecture").unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let fact = {
            let mut engine = lease.engine.lock().unwrap();
            let source = engine
                .sync_project_document(root, &project_id, "README.md")
                .unwrap()
                .unwrap();
            let epoch = engine.authority_epoch();
            engine
                .commit_project_fact(root, epoch, source, "old architecture fact")
                .unwrap()
        };
        drop(lease);
        router.select_general().unwrap();
        let new_root = temp.path().join("new-source");
        fs::create_dir(&new_root).unwrap();
        fs::set_permissions(&new_root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(new_root.join("README.md"), "old architecture").unwrap();
        let registry = Registry::new(temp.path().join("home/dope-agent"));
        registry.relink(&project_id, &new_root).unwrap();
        router.select_project(&registry, &project_id).unwrap();
        let lease = router.admit().unwrap();
        assert_eq!(
            lease
                .engine
                .lock()
                .unwrap()
                .inspect_document(fact)
                .unwrap()
                .lifecycle,
            "superseded"
        );
    }

    #[test]
    fn owner_correction_keeps_provenance_but_loses_stale_source_eligibility() {
        let (temp, router, project_id) = project();
        let root_path = temp.path().join("source");
        fs::write(root_path.join("README.md"), "old architecture").unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        let source = engine
            .sync_project_document(root, &project_id, "README.md")
            .unwrap()
            .unwrap();
        let epoch = engine.authority_epoch();
        let fact = engine
            .commit_project_fact(root, epoch, source, "architecture has one service")
            .unwrap();
        let corrected = engine
            .correct_derived(fact, 1, "architecture has two services", None)
            .unwrap();
        assert_eq!(
            engine
                .derived_recall("architecture services", None)
                .unwrap()[0]
                .id,
            corrected
        );
        fs::write(root_path.join("README.md"), "new architecture").unwrap();
        engine.recheck_project_sources(root).unwrap();
        assert!(
            engine
                .derived_recall("architecture services", None)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            engine.inspect_document(corrected).unwrap().uncertainty,
            "owner_correction"
        );
        assert_eq!(
            engine.inspect_document(corrected).unwrap().lifecycle,
            "superseded"
        );
        let indexed: i64 = engine
            .connection
            .query_row(
                "SELECT count(*) FROM derived_fts WHERE rowid = ?1",
                [corrected],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(indexed, 0);
    }

    #[test]
    fn queued_fact_from_replaced_file_cannot_commit() {
        let (temp, router, project_id) = project();
        let path = temp.path().join("source/README.md");
        fs::write(&path, "first architecture").unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        let source = engine
            .sync_project_document(root, &project_id, "README.md")
            .unwrap()
            .unwrap();
        let queued_epoch = engine.authority_epoch();
        fs::write(&path, "second architecture").unwrap();
        assert!(
            engine
                .commit_project_fact(root, queued_epoch, source, "first architecture fact")
                .is_err()
        );
        assert!(
            engine
                .derived_recall("architecture", None)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            engine
                .sync_project_document(root, &project_id, "README.md")
                .unwrap()
                .unwrap()
                .1,
            2
        );
    }

    #[test]
    fn invalid_second_fact_rolls_back_first_and_processing_marker() {
        let (temp, router, project_id) = project();
        let excerpt = "Architecture uses a worker.";
        fs::write(temp.path().join("source/README.md"), excerpt).unwrap();
        let lease = router.admit().unwrap();
        let root = lease.root_grant.as_ref().unwrap();
        let mut engine = lease.engine.lock().unwrap();
        let source = engine
            .sync_project_document(root, &project_id, "README.md")
            .unwrap()
            .unwrap();
        let epoch = engine.authority_epoch();
        let valid = crate::context::engine::ProjectFact {
            kind: "architecture".into(),
            text: "Architecture uses a worker".into(),
            line: 1,
        };
        let invalid = crate::context::engine::ProjectFact {
            kind: "architecture".into(),
            text: "Bad second fact".into(),
            line: 0,
        };
        assert!(
            engine
                .commit_project_facts(root, epoch, source, excerpt, &[valid.clone(), invalid])
                .is_err()
        );
        assert!(engine.project_source_pending(source, excerpt).unwrap());
        assert!(
            engine
                .derived_recall("architecture worker", None)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            engine
                .commit_project_facts(root, epoch, source, excerpt, &[valid])
                .unwrap()
                .len(),
            1
        );
        assert!(!engine.project_source_pending(source, excerpt).unwrap());
    }
}

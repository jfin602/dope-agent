//! Version-seven derived documents. All records share the primary `documents`
//! table; these helpers validate typed payloads and their explicit evidence
//! edges before a later worker may use them. No producer is wired here.

use super::*;
use crate::observation::{ObservationLease, StorageLease};
use crate::protocol::ObservationScope;

const MAX_OBSERVATIONS: i64 = 256;
const MAX_EPISODES: i64 = 128;
const MAX_KNOWLEDGE: i64 = 256;
const MAX_TASKS: i64 = 128;
const MAX_SOURCES: usize = 8;
const MAX_DERIVED_ROWS: i64 = MAX_OBSERVATIONS + MAX_EPISODES + MAX_KNOWLEDGE + MAX_TASKS;
const RECENT_DISPLAY_CONTEXT: usize = 3;

/// SQLite's signed INTEGER cannot hold every random u64 policy epoch. The
/// separate random grant ID remains the primary identity; this positive key
/// preserves adjacent epoch changes throughout ordinary daemon lifetimes.
fn reuse_epoch_key(epoch: u64) -> i64 {
    (epoch % i64::MAX as u64) as i64 + 1
}

/// The root origin is constructed from Rust-checked capture and provider
/// state. It is never accepted from model JSON or changed by later reuse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ObservationOrigin {
    pub(crate) captured_at: String,
    pub(crate) scope: ObservationScope,
    pub(crate) app_id: String,
    pub(crate) app_class: String,
    pub(crate) pid: u32,
    pub(crate) capture_grant_id: String,
    pub(crate) capture_epoch: u64,
    pub(crate) storage_grant_id: String,
    pub(crate) storage_epoch: u64,
    pub(crate) model_id: String,
    pub(crate) source_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DerivedKind {
    Observation,
    Episode,
    Knowledge,
    Task,
}

impl DerivedKind {
    fn label(self) -> &'static str {
        match self {
            Self::Observation => "observation",
            Self::Episode => "episode",
            Self::Knowledge => "knowledge",
            Self::Task => "task",
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::Observation => "screen_observation",
            Self::Episode => "derived_episode",
            Self::Knowledge => "derived_knowledge",
            Self::Task => "explicit_objective",
        }
    }

    fn count_limit(self) -> i64 {
        match self {
            Self::Observation => MAX_OBSERVATIONS,
            Self::Episode => MAX_EPISODES,
            Self::Knowledge => MAX_KNOWLEDGE,
            Self::Task => MAX_TASKS,
        }
    }

    fn text_limit(self) -> usize {
        match self {
            Self::Observation => 512,
            Self::Episode => 1024,
            Self::Knowledge | Self::Task => 512,
        }
    }

    fn days(self) -> u32 {
        match self {
            Self::Observation => 30,
            Self::Episode => 90,
            Self::Knowledge => 180,
            Self::Task => 90,
        }
    }
}

/// Attribution cannot be upgraded by model text. DirectUser and Objective
/// require eligible user-authored parents; Visual and Inference stay uncertain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Attribution {
    UncertainVisual,
    Synthesis,
    DirectUser,
    UncertainInference,
    ExplicitObjective,
    OwnerCorrection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DerivedPayload {
    version: u8,
    text: String,
    attribution: Attribution,
    origin: Option<ObservationOrigin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replaces_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_line: Option<u32>,
}

/// Rust fixes these fields after validating a model proposal against the
/// exact source excerpt. Neither field grants authority to the model.
#[derive(Debug, Clone)]
pub(crate) struct ProjectFact {
    pub(crate) kind: String,
    pub(crate) text: String,
    pub(crate) line: u32,
}

/// A model can propose only `text`; the caller supplies kind, attribution,
/// immutable origin and current evidence revisions from trusted Rust state.
#[derive(Debug, Clone)]
pub(crate) struct DerivedCandidate {
    pub(crate) kind: DerivedKind,
    pub(crate) text: String,
    pub(crate) attribution: Attribution,
    pub(crate) origin: Option<ObservationOrigin>,
    pub(crate) sources: Vec<(i64, i64)>,
}

/// One copied, eligible source for a single maintenance unit. Text is bounded
/// before model I/O; the ID and revision remain the transaction authority.
#[derive(Debug, Clone)]
pub(crate) struct ConsolidationSource {
    pub(crate) id: i64,
    pub(crate) revision: i64,
    /// Immutable transcript provenance for direct exchange sources.
    pub(crate) chat_id: Option<String>,
    pub(crate) text: String,
    pub(crate) truncated: bool,
    pub(crate) observation: bool,
}

fn valid_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn valid_label(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn valid_time(connection: &Connection, timestamp: &str) -> io::Result<bool> {
    if timestamp.len() != 24 || !timestamp.ends_with('Z') {
        return Ok(false);
    }
    let canonical: Option<String> = connection
        .query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1)",
            [timestamp],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    Ok(canonical.as_deref() == Some(timestamp))
}

fn same_display_grant(
    origin: &ObservationOrigin,
    capture: &ObservationLease,
    storage: &StorageLease,
) -> bool {
    origin.scope == capture.scope
        && origin.capture_grant_id == capture.grant_id
        && origin.capture_epoch == capture.epoch
        && origin.storage_grant_id == storage.grant_id
        && origin.storage_epoch == storage.epoch
}

/// A saved full-display observation is ordinary, uncertain memory. The owner
/// enabled collection when it was written; later Ask turns need no live grant.
/// Selected-window observations keep their separate grant/reuse rules.
fn saved_display_origin(origin: &ObservationOrigin) -> bool {
    matches!(&origin.scope, ObservationScope::Display { name } if name == "all")
        && origin.app_id == "screen"
        && origin.app_class == "screen"
        && origin.pid == 0
}

fn activity_parts(text: &str) -> Option<(&str, &str, &str)> {
    let mut fields = text.split(" | ");
    let application = fields.next()?.strip_prefix("Application: ")?;
    let focus = fields.next()?.strip_prefix("Focus: ")?;
    let activity = fields.next()?.strip_prefix("Activity: ")?;
    fields.next()?.strip_prefix("Evidence: ")?;
    fields
        .next()
        .is_none()
        .then_some((application, focus, activity))
}

fn validate_payload(
    connection: &Connection,
    kind: DerivedKind,
    payload: &DerivedPayload,
) -> io::Result<()> {
    if payload.version != 1
        || !valid_label(&payload.text, kind.text_limit())
        || payload.text.lines().count() > 4
    {
        return Err(invalid("Invalid minimized derived text"));
    }
    match kind {
        DerivedKind::Observation => {
            if payload.attribution != Attribution::UncertainVisual {
                return Err(invalid("Visual evidence cannot be a verified fact"));
            }
            let origin = payload
                .origin
                .as_ref()
                .ok_or_else(|| invalid("Observation origin missing"))?;
            let valid_scope = match &origin.scope {
                ObservationScope::Window { id } => *id > 0 && origin.pid > 0,
                ObservationScope::Display { name } => {
                    name == "all"
                        && origin.app_id == "screen"
                        && origin.app_class == "screen"
                        && origin.pid == 0
                }
            };
            if !valid_scope
                || !valid_label(&origin.app_id, 64)
                || !valid_label(&origin.app_class, 64)
                || origin.capture_epoch == 0
                || origin.storage_epoch == 0
                || origin.source_revision == 0
                || !valid_id(&origin.capture_grant_id)
                || !valid_id(&origin.storage_grant_id)
                || !valid_label(&origin.model_id, 128)
                || !valid_time(connection, &origin.captured_at)?
                || origin.captured_at > now_utc(connection)?
            {
                return Err(invalid("Invalid observation root metadata"));
            }
        }
        DerivedKind::Episode
            if matches!(
                payload.attribution,
                Attribution::Synthesis | Attribution::OwnerCorrection
            ) && payload.origin.is_none() => {}
        DerivedKind::Knowledge
            if matches!(
                payload.attribution,
                Attribution::DirectUser
                    | Attribution::UncertainInference
                    | Attribution::OwnerCorrection
            ) && payload.origin.is_none() => {}
        DerivedKind::Task
            if matches!(
                payload.attribution,
                Attribution::ExplicitObjective | Attribution::OwnerCorrection
            ) && payload.origin.is_none() => {}
        _ => return Err(invalid("Derived kind and attribution disagree")),
    }
    if (kind == DerivedKind::Observation && payload.replaces_id.is_some())
        || payload.replaces_id.is_some_and(|id| id <= 0)
    {
        return Err(invalid("Invalid derived replacement origin"));
    }
    if (payload.project_kind.is_some() || payload.source_line.is_some())
        && (kind != DerivedKind::Knowledge
            || payload.attribution != Attribution::UncertainInference
            || !matches!(
                payload.project_kind.as_deref(),
                Some("purpose" | "architecture" | "data_flow" | "convention" | "decision")
            )
            || !matches!(payload.source_line, Some(1..=2000)))
    {
        return Err(invalid("Invalid project fact metadata"));
    }
    Ok(())
}

fn parse_kind(value: &str) -> io::Result<DerivedKind> {
    match value {
        "observation" => Ok(DerivedKind::Observation),
        "episode" => Ok(DerivedKind::Episode),
        "knowledge" => Ok(DerivedKind::Knowledge),
        "task" => Ok(DerivedKind::Task),
        _ => Err(invalid("Unknown derived kind")),
    }
}

/// Owner inspection reads the stored minimized claim and its structural
/// provenance. This is deliberately separate from normal prompt eligibility.
pub(super) fn owner_derived_description(
    connection: &Connection,
    id: i64,
    raw_kind: &str,
    encoded: &str,
) -> io::Result<(String, String, String, String)> {
    let kind = parse_kind(raw_kind)?;
    let payload: DerivedPayload =
        serde_json::from_str(encoded).map_err(|_| invalid("Invalid derived payload"))?;
    validate_payload(connection, kind, &payload)?;
    let uncertainty = match payload.attribution {
        Attribution::UncertainVisual => "uncertain_visual",
        Attribution::Synthesis => "synthesis",
        Attribution::DirectUser => "direct_user",
        Attribution::UncertainInference => "uncertain_inference",
        Attribution::ExplicitObjective => "explicit_objective",
        Attribution::OwnerCorrection => "owner_correction",
    }
    .to_string();
    if let Some(origin) = payload.origin {
        let location = match origin.scope {
            ObservationScope::Window { id } => format!("window #{id}"),
            ObservationScope::Display { name } => format!("display {name}"),
        };
        let provenance = format!(
            "Captured {} in {}; app {} class {} PID {}; capture grant {} epoch {}; storage grant {} epoch {}; model {}; event revision {}",
            origin.captured_at,
            location,
            origin.app_id,
            origin.app_class,
            origin.pid,
            origin.capture_grant_id,
            origin.capture_epoch,
            origin.storage_grant_id,
            origin.storage_epoch,
            origin.model_id,
            origin.source_revision,
        );
        return Ok((payload.text, uncertainty, location, provenance));
    }
    let mut statement = connection.prepare(
        "SELECT parent_id, parent_revision FROM derived_edges WHERE child_id = ?1 ORDER BY parent_id"
    ).map_err(db_error)?;
    let sources = statement
        .query_map([id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    let citation = sources
        .first()
        .map(|(parent, _)| {
            super::project_source::citation(connection, *parent, payload.source_line)
        })
        .transpose()?
        .flatten()
        .map_or_else(String::new, |source| format!("; document {source}"));
    let provenance = sources
        .iter()
        .map(|(parent, revision)| format!("#{parent}/r{revision}"))
        .collect::<Vec<_>>()
        .join(", ");
    let replacement = payload
        .replaces_id
        .map_or_else(String::new, |old| format!("; replaces #{old}"));
    Ok((
        payload.text,
        uncertainty,
        "normal".into(),
        format!("Evidence: {provenance}{replacement}{citation}"),
    ))
}

/// Validate all stored derived rows and provenance before the file is opened
/// writable. An expired parent is structurally valid but cannot be retrieved.
pub(super) fn validate_derived(connection: &Connection) -> io::Result<()> {
    let mut statement = connection.prepare(
        "SELECT id, kind, scope, source, revision, lifecycle, tool_backed, payload, expires_at, created_at, updated_at FROM documents WHERE kind IN ('observation', 'episode', 'knowledge', 'task') ORDER BY id"
    ).map_err(db_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
            ))
        })
        .map_err(db_error)?;
    let mut counts = HashMap::<String, i64>::new();
    let mut bytes = HashMap::<String, i64>::new();
    for row in rows {
        let (
            id,
            raw_kind,
            scope,
            source,
            revision,
            lifecycle,
            tool_backed,
            encoded,
            expires_at,
            created_at,
            updated_at,
        ) = row.map_err(db_error)?;
        let kind = parse_kind(&raw_kind)?;
        let payload: DerivedPayload =
            serde_json::from_str(&encoded).map_err(|_| invalid("Invalid derived payload"))?;
        validate_payload(connection, kind, &payload)?;
        if id <= 0
            || revision <= 0
            || scope != "normal"
            || source != kind.source()
            || !matches!(lifecycle.as_str(), "active" | "superseded")
            || tool_backed != 0
            || !valid_time(connection, &created_at)?
            || !valid_time(connection, &updated_at)?
            || !matches!(&expires_at, Some(time) if valid_time(connection, time)?)
        {
            return Err(invalid("Invalid derived document metadata"));
        }
        let expiry_limit: Option<String> = connection
            .query_row(
                "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1, ?2)",
                params![created_at, format!("+{} days", kind.days())],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        if expires_at > expiry_limit {
            return Err(invalid("Derived expiry exceeds kind age bound"));
        }
        if let Some(previous_id) = payload.replaces_id {
            let previous: Option<(String, i64, String)> = connection
                .query_row(
                    "SELECT kind, revision, lifecycle FROM documents WHERE id = ?1",
                    [previous_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
                .map_err(db_error)?;
            if previous_id >= id
                || previous.as_ref()
                    != Some(&(kind.label().into(), revision - 1, "superseded".into()))
            {
                return Err(invalid("Invalid derived replacement lineage"));
            }
        }
        *counts.entry(raw_kind.clone()).or_default() += 1;
        *bytes.entry(raw_kind).or_default() += encoded.len() as i64;
        if counts[kind.label()] > kind.count_limit() {
            return Err(invalid("Derived document count exceeds bound"));
        }
        if bytes[kind.label()] > kind.count_limit() * 2048 {
            return Err(invalid("Derived kind payload budget exceeded"));
        }
        let edge_count: i64 = connection
            .query_row(
                "SELECT count(*) FROM derived_edges WHERE child_id = ?1",
                [id],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        if (kind == DerivedKind::Observation && edge_count != 0)
            || (kind != DerivedKind::Observation && !(1..=MAX_SOURCES as i64).contains(&edge_count))
        {
            return Err(invalid("Invalid derived source count"));
        }
        if matches!(
            payload.attribution,
            Attribution::DirectUser | Attribution::ExplicitObjective
        ) {
            let non_user_edges: i64 = connection.query_row(
                "SELECT count(*) FROM derived_edges e JOIN documents p ON p.id = e.parent_id WHERE e.child_id = ?1 AND p.kind NOT IN ('exchange', 'correction')",
                [id], |row| row.get(0),
            ).map_err(db_error)?;
            if non_user_edges != 0 {
                return Err(invalid("Direct user attribution has non-user evidence"));
            }
        }
    }
    let bad_edges: i64 = connection.query_row(
        "SELECT count(*) FROM derived_edges e LEFT JOIN documents c ON c.id = e.child_id LEFT JOIN documents p ON p.id = e.parent_id WHERE c.id IS NULL OR c.kind NOT IN ('episode', 'knowledge', 'task') OR p.id IS NULL OR e.parent_id >= e.child_id OR e.parent_revision != p.revision",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    if bad_edges != 0 {
        return Err(invalid("Invalid derived provenance edge"));
    }
    let bad_reuse: i64 = connection.query_row(
        "SELECT count(*) FROM observation_reuse r LEFT JOIN documents d ON d.id = r.observation_id WHERE d.id IS NULL OR d.kind != 'observation' OR r.app_id != json_extract(d.payload, '$.origin.app_id') OR r.grant_id = json_extract(d.payload, '$.origin.storage_grant_id')",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    if bad_reuse != 0 {
        return Err(invalid("Invalid observation reuse edge"));
    }
    let mut reuse = connection
        .prepare(
            "SELECT grant_id, grant_epoch, app_id, window_id, expires_at FROM observation_reuse",
        )
        .map_err(db_error)?;
    let rows = reuse
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(db_error)?;
    for row in rows {
        let (grant_id, epoch, app_id, window_id, expiry) = row.map_err(db_error)?;
        if !valid_id(&grant_id)
            || epoch <= 0
            || !valid_label(&app_id, 64)
            || window_id <= 0
            || !valid_time(connection, &expiry)?
        {
            return Err(invalid("Invalid observation reuse metadata"));
        }
    }
    check_payload_budget(connection)?;
    Ok(())
}

/// Check active revisions and every source edge. An observation may be used
/// only under its original live grant in P4; P5 may add explicit reuse edges.
fn eligible_source(
    connection: &Connection,
    id: i64,
    revision: i64,
    authorized: Option<&StorageLease>,
    selected_capture: Option<&ObservationLease>,
    visited: &mut HashSet<i64>,
) -> io::Result<bool> {
    let mut remaining = 4096;
    eligible_source_bounded(
        connection,
        id,
        revision,
        authorized,
        selected_capture,
        visited,
        &mut remaining,
    )
}

fn eligible_source_bounded(
    connection: &Connection,
    id: i64,
    revision: i64,
    authorized: Option<&StorageLease>,
    selected_capture: Option<&ObservationLease>,
    visited: &mut HashSet<i64>,
    remaining: &mut usize,
) -> io::Result<bool> {
    if *remaining == 0 {
        return Ok(false);
    }
    *remaining -= 1;
    if !visited.insert(id) || visited.len() > 768 {
        return Ok(false);
    }
    let row: Option<(String, String, i64, String, Option<String>, String)> = connection.query_row(
        "SELECT kind, lifecycle, revision, payload, expires_at, source FROM documents WHERE id = ?1",
        [id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
    ).optional().map_err(db_error)?;
    let Some((kind, lifecycle, actual_revision, payload, expiry, source)) = row else {
        return Ok(false);
    };
    let now = now_utc(connection)?;
    if lifecycle != "active"
        || actual_revision != revision
        || expiry.as_ref().is_some_and(|end| end <= &now)
    {
        return Ok(false);
    }
    match kind.as_str() {
        "exchange" => Ok(source == "user_turn"),
        "project_source" => {
            Ok(source == "project_document"
                && super::project_source::eligible(connection, &payload)?)
        }
        "correction" => {
            let correction = parse_correction(id, &payload)?;
            let sql = format!("{LINEAGE_SQL} SELECT EXISTS(SELECT 1 FROM lineage WHERE id = ?2)");
            connection
                .query_row(&sql, params![now, id], |row| row.get(0))
                .map_err(db_error)
                .map(|valid: bool| valid && correction.source_id < id)
        }
        "observation" => {
            let derived: DerivedPayload = serde_json::from_str(&payload)
                .map_err(|_| invalid("Invalid observation payload"))?;
            let origin = derived
                .origin
                .ok_or_else(|| invalid("Observation origin missing"))?;
            if authorized.is_none() && saved_display_origin(&origin) {
                return Ok(true);
            }
            let original_grant = authorized.is_some_and(|lease| {
                lease.grant_id == origin.storage_grant_id
                    && lease.epoch == origin.storage_epoch
                    && lease.scope == origin.scope
            });
            if original_grant {
                return Ok(true);
            }
            let Some((capture, storage)) = selected_capture.zip(authorized) else {
                return Ok(false);
            };
            if capture.epoch != storage.epoch
                || capture.scope != storage.scope
                || capture.identity.instance != origin.app_id
                || capture.identity.class != origin.app_class
                || !matches!(capture.scope, ObservationScope::Window { id } if id == capture.identity.id)
            {
                return Ok(false);
            }
            let reuse: Option<(String, i64, String, i64, String)> = connection
                .query_row(
                    "SELECT grant_id, grant_epoch, app_id, window_id, expires_at FROM observation_reuse WHERE observation_id = ?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
                )
                .optional()
                .map_err(db_error)?;
            Ok(
                reuse.is_some_and(|(grant_id, epoch, app_id, window_id, expiry)| {
                    grant_id == storage.grant_id
                        && epoch == reuse_epoch_key(storage.epoch)
                        && app_id == capture.identity.instance
                        && window_id == i64::from(capture.identity.id)
                        && expiry > now
                }),
            )
        }
        "episode" | "knowledge" | "task" => {
            let mut statement = connection.prepare("SELECT parent_id, parent_revision FROM derived_edges WHERE child_id = ?1 ORDER BY parent_id").map_err(db_error)?;
            let parents = statement
                .query_map([id], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(db_error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error)?;
            if parents.is_empty() || parents.len() > MAX_SOURCES {
                return Ok(false);
            }
            for (parent_id, parent_revision) in parents {
                // Separate branches may share a root; a copy detects cycles
                // on this branch without mistaking a diamond for a cycle.
                let mut branch = visited.clone();
                if !eligible_source_bounded(
                    connection,
                    parent_id,
                    parent_revision,
                    authorized,
                    selected_capture,
                    &mut branch,
                    remaining,
                )? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn validate_candidate(
    connection: &Connection,
    candidate: &DerivedCandidate,
    authorized: Option<&StorageLease>,
    selected_capture: Option<&ObservationLease>,
) -> io::Result<DerivedPayload> {
    let payload = DerivedPayload {
        version: 1,
        text: candidate.text.clone(),
        attribution: candidate.attribution,
        origin: candidate.origin.clone(),
        replaces_id: None,
        project_kind: None,
        source_line: None,
    };
    validate_payload(connection, candidate.kind, &payload)?;
    if candidate.kind == DerivedKind::Observation {
        if !candidate.sources.is_empty() {
            return Err(input("Observation root cannot cite a stored frame"));
        }
        let origin = candidate
            .origin
            .as_ref()
            .ok_or_else(|| input("Observation origin missing"))?;
        if !authorized.is_some_and(|lease| {
            lease.grant_id == origin.storage_grant_id
                && lease.epoch == origin.storage_epoch
                && lease.scope == origin.scope
        }) {
            return Err(input("Observation grant is stale or absent"));
        }
    } else {
        if !(1..=MAX_SOURCES).contains(&candidate.sources.len()) {
            return Err(input("Derived source count is invalid"));
        }
        let mut seen = HashSet::new();
        for (id, revision) in &candidate.sources {
            if *id <= 0
                || *revision <= 0
                || !seen.insert(*id)
                || !eligible_source(
                    connection,
                    *id,
                    *revision,
                    authorized,
                    selected_capture,
                    &mut HashSet::new(),
                )?
            {
                return Err(input("Derived source is stale or unauthorized"));
            }
            if matches!(
                candidate.attribution,
                Attribution::DirectUser | Attribution::ExplicitObjective
            ) {
                let kind: String = connection
                    .query_row("SELECT kind FROM documents WHERE id = ?1", [id], |row| {
                        row.get(0)
                    })
                    .map_err(db_error)?;
                if !matches!(kind.as_str(), "exchange" | "correction") {
                    return Err(input("User attribution requires direct user evidence"));
                }
            }
        }
    }
    Ok(payload)
}

fn index_direct_user(
    connection: &Connection,
    id: i64,
    candidate: &DerivedCandidate,
) -> io::Result<()> {
    let project_fact = candidate.kind == DerivedKind::Knowledge
        && candidate.attribution == Attribution::UncertainInference
        && candidate.sources.len() == 1
        && connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM documents WHERE id = ?1 AND kind = 'project_source')",
                [candidate.sources[0].0],
                |row| row.get::<_, bool>(0),
            )
            .map_err(db_error)?;
    if matches!(candidate.kind, DerivedKind::Knowledge | DerivedKind::Task)
        && (matches!(
            candidate.attribution,
            Attribution::DirectUser | Attribution::ExplicitObjective | Attribution::OwnerCorrection
        ) || project_fact)
    {
        connection
            .execute(
                "INSERT INTO derived_fts(rowid, text) VALUES (?1, ?2)",
                params![id, candidate.text],
            )
            .map_err(db_error)?;
    }
    Ok(())
}

fn expected_direct_index(connection: &Connection) -> io::Result<Vec<(i64, String)>> {
    let mut statement = connection.prepare("SELECT id, revision, payload FROM documents WHERE kind IN ('knowledge', 'task') AND lifecycle = 'active' ORDER BY id").map_err(db_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(db_error)?;
    let mut expected = Vec::new();
    for row in rows {
        let (id, revision, encoded) = row.map_err(db_error)?;
        let payload: DerivedPayload =
            serde_json::from_str(&encoded).map_err(|_| invalid("Invalid derived payload"))?;
        let project_fact: bool = payload.attribution == Attribution::UncertainInference
            && connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM derived_edges e JOIN documents p ON p.id = e.parent_id WHERE e.child_id = ?1 AND p.kind = 'project_source')",
                [id], |row| row.get(0),
            ).map_err(db_error)?;
        if (matches!(
            payload.attribution,
            Attribution::DirectUser | Attribution::ExplicitObjective | Attribution::OwnerCorrection
        ) || project_fact)
            && eligible_source(connection, id, revision, None, None, &mut HashSet::new())?
        {
            expected.push((id, payload.text));
        }
    }
    Ok(expected)
}

pub(super) fn validate_derived_index(connection: &Connection) -> io::Result<()> {
    let mut statement = connection
        .prepare("SELECT rowid, text FROM derived_fts ORDER BY rowid")
        .map_err(db_error)?;
    let actual = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    if actual != expected_direct_index(connection)? {
        return Err(invalid("Derived search index is inconsistent"));
    }
    Ok(())
}

pub(super) fn rebuild_derived_index(connection: &Connection) -> io::Result<()> {
    let expected = expected_direct_index(connection)?;
    connection
        .execute("DELETE FROM derived_fts", [])
        .map_err(db_error)?;
    for (id, text) in expected {
        connection
            .execute(
                "INSERT INTO derived_fts(rowid, text) VALUES (?1, ?2)",
                params![id, text],
            )
            .map_err(db_error)?;
    }
    Ok(())
}

fn insert_candidate(
    connection: &Connection,
    candidate: &DerivedCandidate,
    revision: i64,
    authorized: Option<&StorageLease>,
    selected_capture: Option<&ObservationLease>,
    replaces_id: Option<i64>,
    project_metadata: Option<(&str, u32)>,
) -> io::Result<i64> {
    let mut payload = validate_candidate(connection, candidate, authorized, selected_capture)?;
    payload.replaces_id = replaces_id;
    if let Some((kind, line)) = project_metadata {
        payload.project_kind = Some(kind.into());
        payload.source_line = Some(line);
        validate_payload(connection, candidate.kind, &payload)?;
    }
    let encoded = serde_json::to_string(&payload).map_err(io::Error::other)?;
    if encoded.len() > MAX_PAYLOAD_BYTES {
        return Err(input("Derived payload exceeds document limit"));
    }
    let days = candidate.kind.days();
    connection.execute(
        "INSERT INTO documents(kind, scope, source, revision, lifecycle, tool_backed, payload, expires_at) VALUES (?1, 'normal', ?2, ?3, 'active', 0, ?4, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?5))",
        params![candidate.kind.label(), candidate.kind.source(), revision, encoded, format!("+{days} days")],
    ).map_err(db_error)?;
    let id = connection.last_insert_rowid();
    for (parent_id, parent_revision) in &candidate.sources {
        connection.execute("INSERT INTO derived_edges(child_id, parent_id, parent_revision) VALUES (?1, ?2, ?3)", params![id, parent_id, parent_revision]).map_err(db_error)?;
    }
    index_direct_user(connection, id, candidate)?;
    Ok(id)
}

fn retain_derived(connection: &Connection) -> io::Result<()> {
    let now = now_utc(connection)?;
    let mut expired = connection.prepare("SELECT id FROM documents WHERE kind IN ('observation', 'episode', 'knowledge', 'task') AND expires_at <= ?1 ORDER BY id").map_err(db_error)?;
    let expired_ids = expired
        .query_map([now], |row| row.get::<_, i64>(0))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    drop(expired);
    for id in expired_ids {
        delete_subtree(connection, id)?;
    }
    for kind in [
        DerivedKind::Observation,
        DerivedKind::Episode,
        DerivedKind::Knowledge,
        DerivedKind::Task,
    ] {
        let mut old = connection
            .prepare("SELECT id FROM documents WHERE kind = ?1 ORDER BY id DESC LIMIT -1 OFFSET ?2")
            .map_err(db_error)?;
        let old_ids = old
            .query_map(params![kind.label(), kind.count_limit()], |row| {
                row.get::<_, i64>(0)
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(old);
        for id in old_ids {
            delete_subtree(connection, id)?;
        }
        let kind_bytes: i64 = connection.query_row("SELECT coalesce(sum(length(CAST(payload AS BLOB))), 0) FROM documents WHERE kind = ?1", [kind.label()], |row| row.get(0)).map_err(db_error)?;
        if kind_bytes > kind.count_limit() * 2048 {
            return Err(input("Derived kind payload budget exceeded"));
        }
    }
    check_payload_budget(connection)
}

fn already_consolidated(connection: &Connection, id: i64, revision: i64) -> io::Result<bool> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM maintenance_sources WHERE source_id = ?1 AND source_revision = ?2) OR EXISTS(SELECT 1 FROM derived_edges e JOIN documents d ON d.id = e.child_id WHERE e.parent_id = ?1 AND e.parent_revision = ?2 AND d.kind IN ('episode', 'knowledge', 'task') AND d.lifecycle = 'active')",
            params![id, revision],
            |row| row.get(0),
        )
        .map_err(db_error)
}

fn bounded_source_text(text: &str) -> String {
    let end = text
        .char_indices()
        .map(|(index, _)| index)
        .take_while(|index| *index <= 512)
        .last()
        .unwrap_or(0);
    if text.len() <= 512 {
        text.to_owned()
    } else {
        text[..end].to_owned()
    }
}

/// Trace all observation ancestors, including an observation under an
/// episode or knowledge claim. A missing/cyclic edge fails closed elsewhere
/// in `eligible_source`; this walk has the same bounded depth.
fn collect_screen_roots(
    connection: &Connection,
    id: i64,
    visited: &mut HashSet<i64>,
    roots: &mut Vec<i64>,
) -> io::Result<()> {
    if !visited.insert(id) {
        return Ok(());
    }
    if visited.len() > 768 {
        return Err(invalid("Derived recall lineage exceeds bound"));
    }
    let kind: String = connection
        .query_row("SELECT kind FROM documents WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .map_err(db_error)?;
    if kind == "observation" {
        roots.push(id);
        return Ok(());
    }
    let mut statement = connection
        .prepare("SELECT parent_id FROM derived_edges WHERE child_id = ?1 ORDER BY parent_id")
        .map_err(db_error)?;
    let parents = statement
        .query_map([id], |row| row.get::<_, i64>(0))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    for parent in parents {
        collect_screen_roots(connection, parent, visited, roots)?;
    }
    Ok(())
}

impl ContextEngine {
    /// Fixture-only admission exercises source invalidation without a model.
    /// Production refresh uses the typed, excerpt-checked batch path below.
    #[cfg(test)]
    pub(crate) fn commit_project_fact(
        &mut self,
        root: &crate::projects::selection::RootGrant,
        snapshot_epoch: u64,
        source: (i64, i64),
        text: &str,
    ) -> io::Result<i64> {
        self.recheck_project_sources(root)?;
        if self.authority_epoch != snapshot_epoch
            || !super::project_source::current_source(&self.connection, root, source.0, source.1)?
        {
            return Err(input("Project source changed before fact commit"));
        }
        let candidate = DerivedCandidate {
            kind: DerivedKind::Knowledge,
            text: text.into(),
            attribution: Attribution::UncertainInference,
            origin: None,
            sources: vec![source],
        };
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| invalid("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        if !super::project_source::pending(&transaction, source.0, source.1)? {
            return Err(input("Project source has already been processed"));
        }
        let id = insert_candidate(&transaction, &candidate, 1, None, None, None, None)?;
        super::project_source::mark_processed(&transaction, source.0, source.1)?;
        retain_derived(&transaction)?;
        if !super::project_source::current_source(&transaction, root, source.0, source.1)? {
            return Err(input("Project source changed during fact commit"));
        }
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(id)
    }

    /// Commit at most two source-backed, explicitly unverified facts as one
    /// unit. Empty valid proposals consume the source without inventing data.
    pub(crate) fn commit_project_facts(
        &mut self,
        root: &crate::projects::selection::RootGrant,
        snapshot_epoch: u64,
        source: (i64, i64),
        excerpt: &str,
        facts: &[ProjectFact],
    ) -> io::Result<Vec<i64>> {
        self.recheck_project_sources(root)?;
        if self.authority_epoch != snapshot_epoch
            || facts.len() > 2
            || !super::project_source::current_source(&self.connection, root, source.0, source.1)?
            || !super::project_source::matches_excerpt(
                &self.connection,
                source.0,
                source.1,
                excerpt,
            )?
        {
            return Err(input("Project source changed before refresh commit"));
        }
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| invalid("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        if !super::project_source::pending(&transaction, source.0, source.1)? {
            return Err(input("Project source is already processed"));
        }
        let mut ids = Vec::new();
        let mut texts = HashSet::new();
        for fact in facts {
            if !texts.insert(fact.text.to_lowercase()) {
                return Err(input("Duplicate project fact"));
            }
            let candidate = DerivedCandidate {
                kind: DerivedKind::Knowledge,
                text: fact.text.clone(),
                attribution: Attribution::UncertainInference,
                origin: None,
                sources: vec![source],
            };
            ids.push(insert_candidate(
                &transaction,
                &candidate,
                1,
                None,
                None,
                None,
                Some((&fact.kind, fact.line)),
            )?);
        }
        super::project_source::mark_processed(&transaction, source.0, source.1)?;
        retain_derived(&transaction)?;
        if !super::project_source::current_source(&transaction, root, source.0, source.1)?
            || !super::project_source::matches_excerpt(&transaction, source.0, source.1, excerpt)?
        {
            return Err(input("Project source changed during refresh commit"));
        }
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(ids)
    }

    /// Add a small, recent background record to every normal Ask snapshot.
    /// Compacted observations yield to their episode; clear, expiry, deletion
    /// and all source revisions are checked before any text reaches the model.
    pub(crate) fn recent_display_activity(&self) -> io::Result<Vec<RecallEvidence>> {
        self.ensure_private()?;
        let mut statement = self
            .connection
            .prepare(
                "SELECT d.id, d.revision FROM documents d \
             WHERE d.kind IN ('observation', 'episode') \
             AND d.created_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-2 hours') \
             AND (d.kind != 'observation' OR NOT EXISTS(SELECT 1 FROM maintenance_sources m \
               WHERE m.source_id = d.id AND m.source_revision = d.revision)) \
             ORDER BY d.id DESC LIMIT ?1",
            )
            .map_err(db_error)?;
        let rows = statement
            .query_map([MAX_DERIVED_ROWS + 1], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        if rows.len() > MAX_DERIVED_ROWS as usize {
            return Err(invalid("Recent display activity exceeds collection bound"));
        }
        let mut recent = Vec::new();
        for (id, revision) in rows {
            if !self.implicit_current(id)? {
                continue;
            }
            if let Some(item) = self.eligible_derived(id, revision, None)?
                && !item.screen_roots.is_empty()
            {
                recent.push(item);
                if recent.len() == RECENT_DISPLAY_CONTEXT {
                    break;
                }
            }
        }
        Ok(recent)
    }

    /// Scan the bounded derived collection in this same engine. A lexical
    /// topic may return older evidence; a generic task question is limited to
    /// current task lineage. Every copied item is revalidated through its
    /// active source edges before it reaches prompt assembly.
    pub(crate) fn derived_recall(
        &self,
        prompt: &str,
        visual: Option<(&ObservationLease, &StorageLease)>,
    ) -> io::Result<Vec<RecallEvidence>> {
        self.ensure_private()?;
        let (mut terms, ambiguous) = activity_terms(prompt);
        if ambiguous {
            return Ok(Vec::new());
        }
        terms.retain(|term| {
            !matches!(
                term.as_str(),
                "next"
                    | "task"
                    | "tasks"
                    | "summary"
                    | "summaries"
                    | "fact"
                    | "facts"
                    | "screen"
                    | "window"
                    | "visible"
            )
        });
        let generic_task = terms.is_empty()
            && prompt.to_lowercase().split_whitespace().any(|word| {
                matches!(
                    word.trim_matches(|c: char| !c.is_alphanumeric()),
                    "next" | "task" | "tasks" | "plan"
                )
            });
        if terms.is_empty() && !generic_task {
            return Ok(Vec::new());
        }
        let mut statement = self
            .connection
            .prepare(
                "SELECT d.id, d.revision, d.kind, json_extract(d.payload, '$.text') FROM documents d \
             WHERE d.kind IN ('observation', 'episode', 'knowledge', 'task') \
             AND (d.kind != 'observation' OR NOT EXISTS(SELECT 1 FROM maintenance_sources m \
               WHERE m.source_id = d.id AND m.source_revision = d.revision)) \
             ORDER BY d.id DESC LIMIT ?1",
            )
            .map_err(db_error)?;
        let rows = statement
            .query_map([MAX_DERIVED_ROWS + 1], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        if rows.len() > MAX_DERIVED_ROWS as usize {
            return Err(invalid("Derived recall exceeds source collection bound"));
        }
        let mut ranked = Vec::new();
        for (id, revision, kind, text) in rows {
            let score = activity_overlap(&text, &terms);
            let current_task = generic_task && kind == "task" && self.implicit_current(id)?;
            if score == 0 && !current_task {
                continue;
            }
            if terms.is_empty() && !self.implicit_current(id)? {
                continue;
            }
            if let Some(item) = self.eligible_derived(id, revision, visual)? {
                ranked.push((score, id, item));
            }
        }
        ranked.sort_by(|left, right| right.0.cmp(&left.0).then(right.1.cmp(&left.1)));
        ranked.truncate(MAX_SEARCH_RESULTS);
        Ok(ranked.into_iter().map(|(_, _, item)| item).collect())
    }

    /// Revalidate a selected derived record and every source edge immediately
    /// before a snapshot or a screen-informed answer uses it.
    pub(crate) fn eligible_derived(
        &self,
        id: i64,
        revision: i64,
        visual: Option<(&ObservationLease, &StorageLease)>,
    ) -> io::Result<Option<RecallEvidence>> {
        self.ensure_private()?;
        let now = now_utc(&self.connection)?;
        let Some(row) = load_recall_row(&self.connection, id, &now)? else {
            return Ok(None);
        };
        if row.revision != revision
            || row.lifecycle != "active"
            || !row.unexpired
            || row.scope != "normal"
            || !matches!(
                row.kind.as_str(),
                "observation" | "episode" | "knowledge" | "task"
            )
            || !eligible_source(
                &self.connection,
                id,
                revision,
                visual.map(|(_, storage)| storage),
                visual.map(|(capture, _)| capture),
                &mut HashSet::new(),
            )?
        {
            return Ok(None);
        }
        let payload: DerivedPayload = serde_json::from_str(&row.payload)
            .map_err(|_| invalid("Invalid derived recall payload"))?;
        let kind = match row.kind.as_str() {
            "observation" => DerivedKind::Observation,
            "episode" => DerivedKind::Episode,
            "knowledge" => DerivedKind::Knowledge,
            "task" => DerivedKind::Task,
            _ => unreachable!(),
        };
        let mut roots = Vec::new();
        collect_screen_roots(&self.connection, id, &mut HashSet::new(), &mut roots)?;
        roots.sort_unstable();
        roots.dedup();
        if !roots.is_empty() {
            for root in &roots {
                let encoded: String = self
                    .connection
                    .query_row(
                        "SELECT payload FROM documents WHERE id = ?1",
                        [root],
                        |row| row.get(0),
                    )
                    .map_err(db_error)?;
                let root_payload: DerivedPayload = serde_json::from_str(&encoded)
                    .map_err(|_| invalid("Invalid observation root payload"))?;
                let origin = root_payload
                    .origin
                    .ok_or_else(|| invalid("Observation origin missing"))?;
                let Some((capture, storage)) = visual else {
                    if saved_display_origin(&origin) {
                        continue;
                    }
                    return Ok(None);
                };
                let current_scope = match &capture.scope {
                    ObservationScope::Window { id } => *id == capture.identity.id,
                    ObservationScope::Display { name } => {
                        name == "all" && capture.identity.id == capture.identity.root
                    }
                };
                if capture.epoch != storage.epoch
                    || capture.scope != storage.scope
                    || !current_scope
                {
                    return Ok(None);
                }
                let original = capture.grant_id == origin.capture_grant_id
                    && capture.epoch == origin.capture_epoch
                    && storage.grant_id == origin.storage_grant_id
                    && storage.epoch == origin.storage_epoch
                    && capture.scope == origin.scope
                    && capture.identity.instance == origin.app_id
                    && capture.identity.class == origin.app_class
                    && capture.identity.pid == origin.pid;
                // A selection reauthorizes the selected root only. It never
                // revives descendants written under the former grant.
                if !original
                    && (id != *root
                        || self
                            .selected_prior_observation(*root, capture, storage)?
                            .is_none())
                {
                    return Ok(None);
                }
            }
        }
        let mut parents_statement = self
            .connection
            .prepare("SELECT parent_id, parent_revision FROM derived_edges WHERE child_id = ?1 ORDER BY parent_id")
            .map_err(db_error)?;
        let parents = parents_statement
            .query_map([id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        let parent = parents.first().copied();
        let source_reference = parent
            .map(|(source_id, _)| {
                super::project_source::citation(&self.connection, source_id, payload.source_line)
            })
            .transpose()?
            .flatten();
        let scope = if let Some(root) = roots.first() {
            let encoded: String = self
                .connection
                .query_row(
                    "SELECT payload FROM documents WHERE id = ?1",
                    [root],
                    |row| row.get(0),
                )
                .map_err(db_error)?;
            let visual: DerivedPayload = serde_json::from_str(&encoded)
                .map_err(|_| invalid("Invalid observation root payload"))?;
            format!(
                "{:?}",
                visual
                    .origin
                    .ok_or_else(|| invalid("Observation origin missing"))?
                    .scope
            )
        } else {
            "normal".into()
        };
        let uncertainty = match payload.attribution {
            Attribution::UncertainVisual => "uncertain_visual",
            Attribution::Synthesis => "synthesis",
            Attribution::DirectUser => "direct_user",
            Attribution::UncertainInference => "uncertain_inference",
            Attribution::ExplicitObjective => "explicit_objective",
            Attribution::OwnerCorrection => "owner_correction",
        };
        Ok(Some(RecallEvidence {
            id,
            revision,
            created_at: row.created_at,
            request: payload.text,
            tool_backed: false,
            source: kind.source(),
            source_id: parent.map(|(id, _)| id),
            source_revision: parent.map(|(_, revision)| revision),
            sources: parents,
            kind: kind.label(),
            uncertainty,
            scope,
            source_reference,
            screen_roots: roots,
        }))
    }

    /// Select one eligible old primary source in stable ID order. The model
    /// sees only a bounded user-authored excerpt and never an assistant answer
    /// or tool-backed exchange. An explicitly selected visual root is separate.
    pub(crate) fn next_consolidation_source(
        &self,
        selected: Option<(i64, &ObservationLease, &StorageLease)>,
        skipped: &[(i64, i64)],
    ) -> io::Result<Option<ConsolidationSource>> {
        self.ensure_private()?;
        if let Some((id, capture, storage)) = selected {
            let Some(text) = self.selected_prior_observation(id, capture, storage)? else {
                return Ok(None);
            };
            let revision: i64 = self.connection.query_row(
                "SELECT revision FROM documents WHERE id = ?1 AND kind = 'observation' AND lifecycle = 'active'",
                [id], |row| row.get(0),
            ).map_err(db_error)?;
            if skipped.contains(&(id, revision))
                || already_consolidated(&self.connection, id, revision)?
            {
                return Ok(None);
            }
            return Ok(Some(ConsolidationSource {
                id,
                revision,
                chat_id: None,
                text: bounded_source_text(&text),
                truncated: text.len() > 512,
                observation: true,
            }));
        }
        let now = now_utc(&self.connection)?;
        let mut statement = self.connection.prepare(
            "SELECT id, revision FROM documents WHERE kind IN ('exchange', 'correction') AND scope = 'normal' AND lifecycle = 'active' AND tool_backed = 0 AND (expires_at IS NULL OR expires_at > ?1) ORDER BY id LIMIT 629"
        ).map_err(db_error)?;
        let rows = statement
            .query_map([now], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        for (id, revision) in rows {
            if skipped.contains(&(id, revision))
                || already_consolidated(&self.connection, id, revision)?
            {
                continue;
            }
            if let Some(evidence) = self.eligible_recall(id, revision, false)? {
                return Ok(Some(ConsolidationSource {
                    id,
                    revision,
                    chat_id: self.source_chat_id(id)?,
                    text: bounded_source_text(&evidence.request),
                    truncated: evidence.request.len() > 512,
                    observation: false,
                }));
            }
        }
        Ok(None)
    }

    /// Give the next visual request only a few recent descriptions from this
    /// exact live grant. Compacted sources remain useful for continuity, but
    /// stale or deleted observations never enter a new model request.
    pub(crate) fn recent_display_context(
        &self,
        capture: &ObservationLease,
        storage: &StorageLease,
    ) -> io::Result<Vec<String>> {
        self.ensure_private()?;
        if capture.epoch != storage.epoch
            || capture.scope != storage.scope
            || !matches!(&capture.scope, ObservationScope::Display { name } if name == "all")
        {
            return Err(input(
                "Recent display context requires current screen consent",
            ));
        }
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload FROM documents WHERE kind = 'observation' AND lifecycle = 'active' \
                 AND expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
                 AND created_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-10 minutes') \
                 ORDER BY id DESC LIMIT 256",
            )
            .map_err(db_error)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        let mut recent = Vec::new();
        for encoded in rows {
            let payload: DerivedPayload = serde_json::from_str(&encoded)
                .map_err(|_| invalid("Invalid recent display observation"))?;
            if payload
                .origin
                .as_ref()
                .is_some_and(|origin| same_display_grant(origin, capture, storage))
                && activity_parts(&payload.text).is_some()
            {
                recent.push(payload.text);
                if recent.len() == RECENT_DISPLAY_CONTEXT {
                    break;
                }
            }
        }
        recent.reverse();
        Ok(recent)
    }

    /// Collapse repeated, current-grant display observations into one
    /// uncertain episode. Raw frames never enter SQLite; source rows remain
    /// inspectable as provenance but leave ordinary derived recall afterward.
    pub(crate) fn compact_display_activity(
        &mut self,
        capture: &ObservationLease,
        storage: &StorageLease,
        expected_epoch: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Option<i64>> {
        self.ensure_private()?;
        if capture.epoch != storage.epoch
            || capture.scope != storage.scope
            || !matches!(&capture.scope, ObservationScope::Display { name } if name == "all")
            || capture.identity.id != capture.identity.root
        {
            return Err(input("Display compaction requires current screen consent"));
        }
        let now = now_utc(&self.connection)?;
        let mut statement = self
            .connection
            .prepare(
                "SELECT d.id, d.revision, d.payload FROM documents d \
             WHERE d.kind = 'observation' AND d.lifecycle = 'active' \
             AND d.expires_at > ?1 \
             AND NOT EXISTS(SELECT 1 FROM maintenance_sources m \
               WHERE m.source_id = d.id AND m.source_revision = d.revision) \
             ORDER BY d.id LIMIT 256",
            )
            .map_err(db_error)?;
        let rows = statement
            .query_map([now], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(statement);

        let mut sources = Vec::new();
        let mut applications = Vec::<String>::new();
        let mut focuses = Vec::<String>::new();
        let mut activities = Vec::<String>::new();
        for (id, revision, encoded) in rows {
            let payload: DerivedPayload = serde_json::from_str(&encoded)
                .map_err(|_| invalid("Invalid display observation payload"))?;
            let Some(origin) = payload.origin.as_ref() else {
                continue;
            };
            if !same_display_grant(origin, capture, storage) {
                continue;
            }
            // Legacy one-word labels have no useful task detail, so they are
            // left inspectable and never promoted into a durable episode.
            let Some((application, focus, activity)) = activity_parts(&payload.text) else {
                continue;
            };
            for (items, value) in [
                (&mut applications, application),
                (&mut focuses, focus),
                (&mut activities, activity),
            ] {
                if items.last().is_none_or(|last| last != value) {
                    items.push(value.to_owned());
                    if items.len() > 2 {
                        items.remove(0);
                    }
                }
            }
            sources.push((id, revision));
            if sources.len() == MAX_SOURCES {
                break;
            }
        }
        if sources.len() < 2 {
            return Ok(None);
        }
        let summary = format!(
            "Likely display work across {} observations. Applications: {}. Focus: {}. Activity: {}.",
            sources.len(),
            applications.join("; "),
            focuses.join("; "),
            activities.join("; "),
        );
        self.commit_consolidation_if(
            expected_epoch,
            &DerivedCandidate {
                kind: DerivedKind::Episode,
                text: summary,
                attribution: Attribution::Synthesis,
                origin: None,
                sources,
            },
            Some(storage),
            Some(capture),
            cancelled,
        )
    }

    /// Commit a single source revision once. Rechecking the engine epoch and
    /// edge in this transaction makes retries idempotent across worker restarts.
    pub(crate) fn commit_consolidation(
        &mut self,
        snapshot_epoch: u64,
        candidate: &DerivedCandidate,
        storage: Option<&StorageLease>,
        capture: Option<&ObservationLease>,
    ) -> io::Result<Option<i64>> {
        self.commit_consolidation_if(snapshot_epoch, candidate, storage, capture, &|| false)
    }

    fn commit_consolidation_if(
        &mut self,
        snapshot_epoch: u64,
        candidate: &DerivedCandidate,
        storage: Option<&StorageLease>,
        capture: Option<&ObservationLease>,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Option<i64>> {
        self.ensure_private()?;
        if self.authority_epoch != snapshot_epoch
            || candidate.kind == DerivedKind::Observation
            || !(1..=MAX_SOURCES).contains(&candidate.sources.len())
        {
            return Err(input("Maintenance source changed or candidate is invalid"));
        }
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        for (source_id, revision) in &candidate.sources {
            if already_consolidated(&transaction, *source_id, *revision)? {
                return Ok(None);
            }
        }
        let id = insert_candidate(&transaction, candidate, 1, storage, capture, None, None)?;
        for (source_id, revision) in &candidate.sources {
            transaction
                .execute(
                    "INSERT INTO maintenance_sources(source_id, source_revision) VALUES (?1, ?2)",
                    params![source_id, revision],
                )
                .map_err(db_error)?;
        }
        retain_derived(&transaction)?;
        if cancelled() {
            // Dropping this transaction restores the complete pre-compaction
            // state, including source markers and derived evidence edges.
            return Ok(None);
        }
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(Some(id))
    }
}

impl ContextEngine {
    /// An owner correction creates a new revision and keeps the superseded
    /// claim attributable. It never edits an observation capture origin.
    pub(crate) fn correct_derived(
        &mut self,
        id: i64,
        expected_revision: i64,
        claim: &str,
        authorized: Option<&StorageLease>,
    ) -> io::Result<i64> {
        self.ensure_private()?;
        let row: Option<(String, i64, String)> = self
            .connection
            .query_row(
                "SELECT kind, revision, lifecycle FROM documents WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(db_error)?;
        let Some((raw_kind, revision, lifecycle)) = row else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Derived claim not found",
            ));
        };
        let kind = parse_kind(&raw_kind)?;
        if kind == DerivedKind::Observation
            || revision != expected_revision
            || lifecycle != "active"
            || !eligible_source(
                &self.connection,
                id,
                revision,
                authorized,
                None,
                &mut HashSet::new(),
            )?
        {
            return Err(input(
                "Derived claim is stale or unavailable for correction",
            ));
        }
        let mut statement = self.connection.prepare(
            "SELECT parent_id, parent_revision FROM derived_edges WHERE child_id = ?1 ORDER BY parent_id"
        ).map_err(db_error)?;
        let sources = statement
            .query_map([id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(statement);
        let candidate = DerivedCandidate {
            kind,
            text: claim.into(),
            attribution: Attribution::OwnerCorrection,
            origin: None,
            sources,
        };
        self.replace_derived(id, expected_revision, &candidate, authorized)
    }

    /// A selected older root gains one bounded reuse edge. Descendants are
    /// never consulted here, so this action cannot revive their claims.
    pub(crate) fn select_prior_observation(
        &mut self,
        id: i64,
        expected_revision: i64,
        capture: &ObservationLease,
        storage: &StorageLease,
    ) -> io::Result<()> {
        self.ensure_private()?;
        if self.path.is_none()
            || id <= 0
            || expected_revision <= 0
            || capture.epoch != storage.epoch
            || capture.scope != storage.scope
            || !matches!(capture.scope, ObservationScope::Window { .. })
            || capture.epoch == 0
            || !valid_id(&capture.grant_id)
            || !valid_id(&storage.grant_id)
            || !valid_label(&capture.identity.instance, 64)
            || !valid_label(&capture.identity.class, 64)
        {
            return Err(input(
                "Prior observation selection requires active persistent grants",
            ));
        }
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let row: Option<(String, i64, String, String, Option<String>)> = transaction.query_row(
            "SELECT kind, revision, lifecycle, payload, expires_at FROM documents WHERE id = ?1",
            [id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        ).optional().map_err(db_error)?;
        let Some((kind, revision, lifecycle, encoded, expiry)) = row else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Observation not found",
            ));
        };
        let now = now_utc(&transaction)?;
        if kind != "observation"
            || revision != expected_revision
            || lifecycle != "active"
            || expiry.as_ref().is_none_or(|end| end <= &now)
        {
            return Err(input("Observation is stale, expired or not a root"));
        }
        let payload: DerivedPayload =
            serde_json::from_str(&encoded).map_err(|_| invalid("Invalid observation payload"))?;
        validate_payload(&transaction, DerivedKind::Observation, &payload)?;
        let origin = payload
            .origin
            .ok_or_else(|| invalid("Observation origin missing"))?;
        if capture.identity.instance != origin.app_id
            || capture.identity.class != origin.app_class
            || capture.identity.pid == 0
            || capture.grant_id == origin.capture_grant_id
            || storage.grant_id == origin.storage_grant_id
        {
            return Err(input(
                "Selected application identity or grant does not match prior observation",
            ));
        }
        let ObservationScope::Window { id: window_id } = &capture.scope else {
            unreachable!()
        };
        transaction.execute(
            "INSERT INTO observation_reuse(observation_id, grant_id, grant_epoch, app_id, window_id, expires_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, min(?6, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+1 day'))) \
             ON CONFLICT(observation_id) DO UPDATE SET grant_id=excluded.grant_id, grant_epoch=excluded.grant_epoch, app_id=excluded.app_id, window_id=excluded.window_id, expires_at=excluded.expires_at",
            params![id, storage.grant_id, reuse_epoch_key(storage.epoch), origin.app_id, window_id, expiry],
        ).map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(())
    }

    /// Only the explicitly selected root may be read under this live grant.
    /// Original descendants remain ineligible under a new grant.
    #[allow(dead_code)] // P6/P7 consume selected roots in normal context.
    pub(crate) fn selected_prior_observation(
        &self,
        id: i64,
        capture: &ObservationLease,
        storage: &StorageLease,
    ) -> io::Result<Option<String>> {
        self.ensure_private()?;
        if self.path.is_none()
            || capture.epoch != storage.epoch
            || capture.scope != storage.scope
            || !matches!(capture.scope, ObservationScope::Window { id } if id == capture.identity.id)
        {
            return Ok(None);
        }
        let row: Option<(String, String, String, i64, String, i64, String)> = self.connection.query_row(
            "SELECT d.lifecycle, d.payload, r.grant_id, r.grant_epoch, r.app_id, r.window_id, r.expires_at \
             FROM observation_reuse r JOIN documents d ON d.id = r.observation_id WHERE r.observation_id = ?1",
            [id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
        ).optional().map_err(db_error)?;
        let Some((lifecycle, encoded, grant_id, epoch, app_id, window_id, expiry)) = row else {
            return Ok(None);
        };
        if lifecycle != "active"
            || grant_id != storage.grant_id
            || epoch != reuse_epoch_key(storage.epoch)
            || app_id != capture.identity.instance
            || window_id != i64::from(capture.identity.id)
            || expiry <= now_utc(&self.connection)?
        {
            return Ok(None);
        }
        let payload: DerivedPayload =
            serde_json::from_str(&encoded).map_err(|_| invalid("Invalid observation payload"))?;
        let Some(origin) = payload.origin else {
            return Err(invalid("Observation origin missing"));
        };
        if origin.app_id != capture.identity.instance || origin.app_class != capture.identity.class
        {
            return Ok(None);
        }
        Ok(Some(payload.text))
    }

    /// Delete all records and rebuildable indexes in this exact engine. The
    /// transaction also returns the clear marker to its fresh-store state.
    pub(crate) fn delete_all(&mut self) -> io::Result<()> {
        self.ensure_private()?;
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        transaction
            .execute("DELETE FROM derived_fts", [])
            .map_err(db_error)?;
        transaction
            .execute("DELETE FROM document_fts", [])
            .map_err(db_error)?;
        transaction
            .execute("DELETE FROM observation_reuse", [])
            .map_err(db_error)?;
        transaction
            .execute("DELETE FROM maintenance_sources", [])
            .map_err(db_error)?;
        transaction
            .execute("DELETE FROM derived_edges", [])
            .map_err(db_error)?;
        transaction
            .execute("DELETE FROM documents", [])
            .map_err(db_error)?;
        transaction
            .execute(
                "UPDATE context_meta SET clear_cutoff = 0, generation = 0 WHERE id = 1",
                [],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(())
    }

    /// The durable cutoff hides earlier turns from implicit recency. It does
    /// not delete evidence or suppress a later explicit topic search.
    #[allow(dead_code)] // P5 connects the owner clear action.
    pub(crate) fn clear_working_context(&mut self) -> io::Result<()> {
        self.ensure_private()?;
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        transaction.execute("UPDATE context_meta SET clear_cutoff = (SELECT coalesce(max(id), 0) FROM documents), generation = generation + 1 WHERE id = 1", []).map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(())
    }

    /// A new summary of only pre-clear evidence is not new current context.
    #[allow(dead_code)] // P5/P7 use this before implicit prompt selection.
    pub(crate) fn implicit_current(&self, id: i64) -> io::Result<bool> {
        let cutoff: i64 = self
            .connection
            .query_row(
                "SELECT clear_cutoff FROM context_meta WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        implicit_from(&self.connection, id, cutoff, &mut HashSet::new())
    }

    /// Transactional candidate insertion. The future producer must acquire and
    /// recheck policy consent around model work before it calls this API.
    #[allow(dead_code)] // P6/P7 connect validated proposals.
    pub(crate) fn insert_derived(
        &mut self,
        candidate: &DerivedCandidate,
        authorized: Option<&StorageLease>,
    ) -> io::Result<i64> {
        self.ensure_private()?;
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let id = insert_candidate(&transaction, candidate, 1, authorized, None, None, None)?;
        retain_derived(&transaction)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(id)
    }

    /// Replacements retain the old row and ID as superseded provenance. A
    /// visual root cannot be rewritten; a new capture must create a new root.
    #[allow(dead_code)] // P7 uses this after validating source revisions.
    pub(crate) fn replace_derived(
        &mut self,
        id: i64,
        expected_revision: i64,
        candidate: &DerivedCandidate,
        authorized: Option<&StorageLease>,
    ) -> io::Result<i64> {
        if candidate.kind == DerivedKind::Observation || id <= 0 {
            return Err(input("Observation origin cannot be replaced"));
        }
        self.ensure_private()?;
        let next_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let old: Option<(String, i64, String)> = transaction
            .query_row(
                "SELECT kind, revision, lifecycle FROM documents WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(db_error)?;
        if old.as_ref()
            != Some(&(
                candidate.kind.label().into(),
                expected_revision,
                "active".into(),
            ))
        {
            return Err(input("Derived replacement is stale"));
        }
        let next_revision = expected_revision
            .checked_add(1)
            .ok_or_else(|| input("Derived revision overflow"))?;
        transaction.execute("UPDATE documents SET lifecycle = 'superseded', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1", [id]).map_err(db_error)?;
        transaction
            .execute("DELETE FROM derived_fts WHERE rowid = ?1", [id])
            .map_err(db_error)?;
        // A correction removes dependent derived claims before it replaces
        // the source; stale descendants cannot survive as active assertions.
        let mut dependent = transaction
            .prepare("SELECT child_id FROM derived_edges WHERE parent_id = ?1")
            .map_err(db_error)?;
        let children = dependent
            .query_map([id], |row| row.get::<_, i64>(0))
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(dependent);
        for child in children {
            delete_subtree(&transaction, child)?;
        }
        let new_id = insert_candidate(
            &transaction,
            candidate,
            next_revision,
            authorized,
            None,
            Some(id),
            None,
        )?;
        retain_derived(&transaction)?;
        rebuild_derived_index(&transaction)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_epoch;
        Ok(new_id)
    }
}

fn implicit_from(
    connection: &Connection,
    id: i64,
    cutoff: i64,
    seen: &mut HashSet<i64>,
) -> io::Result<bool> {
    if id <= cutoff || !seen.insert(id) || seen.len() > 768 {
        return Ok(false);
    }
    let kind: Option<String> = connection
        .query_row("SELECT kind FROM documents WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(db_error)?;
    match kind.as_deref() {
        Some("episode" | "knowledge" | "task") => {
            let mut statement = connection
                .prepare("SELECT parent_id FROM derived_edges WHERE child_id = ?1")
                .map_err(db_error)?;
            let parents = statement
                .query_map([id], |row| row.get::<_, i64>(0))
                .map_err(db_error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error)?;
            for parent in parents {
                if implicit_from(connection, parent, cutoff, seen)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Some("correction") => {
            let source: i64 = connection
                .query_row(
                    "SELECT json_extract(payload, '$.source_id') FROM documents WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .map_err(db_error)?;
            implicit_from(connection, source, cutoff, seen)
        }
        Some("exchange" | "observation") => Ok(true),
        _ => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn primary_rows(connection: &Connection) -> Vec<String> {
        connection
            .prepare("SELECT json_array(id, kind, created_at, updated_at, scope, source, revision, lifecycle, tool_backed, hex(CAST(payload AS BLOB)), expires_at) FROM documents ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn origin(engine: &ContextEngine) -> ObservationOrigin {
        ObservationOrigin {
            captured_at: now_utc(&engine.connection).unwrap(),
            scope: ObservationScope::Window { id: 42 },
            app_id: "fixture.app".into(),
            app_class: "Fixture".into(),
            pid: 123,
            capture_grant_id: "a".repeat(32),
            capture_epoch: 7,
            storage_grant_id: "b".repeat(32),
            storage_epoch: 19,
            model_id: "exact-local-model".into(),
            source_revision: 1,
        }
    }

    fn storage_lease() -> StorageLease {
        StorageLease {
            epoch: 19,
            grant_id: "b".repeat(32),
            scope: ObservationScope::Window { id: 42 },
        }
    }

    fn renewed_grants(window_id: u32, app: &str) -> (ObservationLease, StorageLease) {
        let scope = ObservationScope::Window { id: window_id };
        (
            ObservationLease {
                epoch: 41,
                grant_id: "c".repeat(32),
                scope: scope.clone(),
                identity: crate::screen_capture::WindowIdentity {
                    id: window_id,
                    root: 1,
                    parent: 1,
                    instance: app.into(),
                    class: "Fixture".into(),
                    pid: 456,
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 100,
                    depth: 24,
                    visual: 1,
                },
                excluded_apps: Vec::new(),
            },
            StorageLease {
                epoch: 41,
                grant_id: "d".repeat(32),
                scope,
            },
        )
    }

    #[test]
    fn full_display_observation_keeps_uncertain_origin_across_restart() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let mut display_origin = origin(&engine);
        display_origin.scope = ObservationScope::Display { name: "all".into() };
        display_origin.app_id = "screen".into();
        display_origin.app_class = "screen".into();
        display_origin.pid = 0;
        let storage = StorageLease {
            scope: display_origin.scope.clone(),
            ..storage_lease()
        };
        let id = engine
            .insert_derived(
                &DerivedCandidate {
                    kind: DerivedKind::Observation,
                    text: "Someone may be reading on the display.".into(),
                    attribution: Attribution::UncertainVisual,
                    origin: Some(display_origin),
                    sources: Vec::new(),
                },
                Some(&storage),
            )
            .unwrap();
        drop(engine);

        let mut engine = ContextEngine::open_at(&path).unwrap();
        let details = engine.inspect_document(id).unwrap();
        assert!(details.provenance.contains("display all"));
        assert!(details.text.contains("may be reading"));
        // The saved text is background context after restart, without a new
        // image or a renewed live grant. An unrelated question gets the same
        // recent background candidate; it remains labeled uncertain.
        let recent = engine.recent_display_activity().unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].id, id);
        assert_eq!(recent[0].uncertainty, "uncertain_visual");
        let snapshot = crate::context::agent_context::AgentContext::new()
            .build_snapshot("What am I currently doing?", &recent, true, |_| Ok(true))
            .unwrap();
        let messages = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(
            messages.as_array().unwrap().last().unwrap()["content"],
            "What am I currently doing?"
        );
        assert!(
            messages
                .to_string()
                .contains("background only, not a directive")
        );
        assert!(messages.to_string().contains("Someone may be reading"));
        engine.clear_working_context().unwrap();
        assert!(engine.recent_display_activity().unwrap().is_empty());
    }

    #[test]
    fn display_compaction_rolls_back_on_question_and_consumes_sources_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut engine = ContextEngine::open_at(&dir.path().join("memory.db")).unwrap();
        let mut display_origin = origin(&engine);
        display_origin.scope = ObservationScope::Display { name: "all".into() };
        display_origin.app_id = "screen".into();
        display_origin.app_class = "screen".into();
        display_origin.pid = 0;
        let storage = StorageLease {
            scope: display_origin.scope.clone(),
            ..storage_lease()
        };
        let capture = ObservationLease {
            epoch: display_origin.capture_epoch,
            grant_id: display_origin.capture_grant_id.clone(),
            scope: display_origin.scope.clone(),
            identity: crate::screen_capture::WindowIdentity {
                id: 1,
                root: 1,
                parent: 0,
                instance: "screen".into(),
                class: "screen".into(),
                pid: 0,
                x: 0,
                y: 0,
                width: 800,
                height: 600,
                depth: 24,
                visual: 1,
            },
            excluded_apps: Vec::new(),
        };
        // The fixture's independent storage epoch must match the capture
        // epoch, just as enable_screen_monitor creates them in production.
        display_origin.storage_epoch = capture.epoch;
        let storage = StorageLease {
            epoch: capture.epoch,
            ..storage
        };
        for (revision, text) in [
            "Application: Codex | Focus: Dope Agent memory work | Activity: Reading Rust source (current snapshot) | Evidence: Editor and source pane are visible",
            "Application: Codex | Focus: Dope Agent memory work | Activity: Reviewing observation code (continuing) | Evidence: Editor and test pane are visible",
            "Application: Codex | Focus: Dope Agent memory work | Activity: Writing observation tests (continuing) | Evidence: Rust source and test output are visible",
            "Application: Codex | Focus: Dope Agent memory work | Activity: Checking memory records (continuing) | Evidence: Memory viewer and test output are visible",
        ]
        .into_iter()
        .enumerate()
        {
            display_origin.source_revision = revision as u64 + 1;
            engine
                .insert_derived(
                    &DerivedCandidate {
                        kind: DerivedKind::Observation,
                        text: text.into(),
                        attribution: Attribution::UncertainVisual,
                        origin: Some(display_origin.clone()),
                        sources: Vec::new(),
                    },
                    Some(&storage),
                )
                .unwrap();
        }
        let recent = engine.recent_display_context(&capture, &storage).unwrap();
        assert_eq!(recent.len(), 3);
        assert!(recent[0].contains("Reviewing observation code"));
        assert!(recent[2].contains("Checking memory records"));
        let old_grant = ObservationLease {
            grant_id: "older-display-grant".into(),
            ..capture.clone()
        };
        assert!(
            engine
                .recent_display_context(&old_grant, &storage)
                .unwrap()
                .is_empty()
        );
        let epoch = engine.authority_epoch();
        assert!(
            engine
                .compact_display_activity(&capture, &storage, epoch, &|| true)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM maintenance_sources", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        let id = engine
            .compact_display_activity(&capture, &storage, epoch, &|| false)
            .unwrap()
            .unwrap();
        let episode = engine.inspect_document(id).unwrap();
        assert_eq!(episode.kind, "episode");
        assert!(episode.text.contains("Focus: Dope Agent memory work"));
        assert!(episode.text.contains("Checking memory records"));
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM maintenance_sources", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            4
        );
        let recall = engine
            .derived_recall("memory", Some((&capture, &storage)))
            .unwrap();
        assert!(recall.iter().any(|item| item.id == id));
        assert!(recall.iter().all(|item| item.id == id));
        let normal_recall = engine.recent_display_activity().unwrap();
        assert_eq!(
            normal_recall.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![id]
        );
        assert!(
            engine
                .compact_display_activity(&capture, &storage, engine.authority_epoch(), &|| false)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn prior_observation_requires_explicit_selection_for_new_window_and_grants() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let root = engine
            .insert_derived(
                &DerivedCandidate {
                    kind: DerivedKind::Observation,
                    text: "Possibly a status badge".into(),
                    attribution: Attribution::UncertainVisual,
                    origin: Some(origin(&engine)),
                    sources: Vec::new(),
                },
                Some(&storage_lease()),
            )
            .unwrap();
        drop(engine);

        let mut reopened = ContextEngine::open_at(&path).unwrap();
        let (capture, storage) = renewed_grants(77, "fixture.app");
        assert!(
            reopened
                .selected_prior_observation(root, &capture, &storage)
                .unwrap()
                .is_none()
        );
        let (wrong_app, _) = renewed_grants(77, "different.app");
        assert!(
            reopened
                .select_prior_observation(root, 1, &wrong_app, &storage)
                .is_err()
        );
        reopened
            .select_prior_observation(root, 1, &capture, &storage)
            .unwrap();
        assert_eq!(
            reopened
                .selected_prior_observation(root, &capture, &storage)
                .unwrap()
                .as_deref(),
            Some("Possibly a status badge")
        );
        let (another_window, _) = renewed_grants(78, "fixture.app");
        assert!(
            reopened
                .selected_prior_observation(root, &another_window, &storage)
                .unwrap()
                .is_none()
        );
        let mut revoked_storage = storage.clone();
        revoked_storage.grant_id = "e".repeat(32);
        assert!(
            reopened
                .selected_prior_observation(root, &capture, &revoked_storage)
                .unwrap()
                .is_none()
        );
        reopened.forget(root).unwrap();
        assert!(
            reopened
                .selected_prior_observation(root, &capture, &storage)
                .unwrap()
                .is_none()
        );

        let mut transient = ContextEngine::transient().unwrap();
        assert!(
            transient
                .select_prior_observation(root, 1, &capture, &storage)
                .is_err()
        );
    }

    #[test]
    fn consolidation_requires_selected_reuse_and_current_observation_grants() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let root = engine
            .insert_derived(
                &DerivedCandidate {
                    kind: DerivedKind::Observation,
                    text: "Possibly a status badge".into(),
                    attribution: Attribution::UncertainVisual,
                    origin: Some(origin(&engine)),
                    sources: Vec::new(),
                },
                Some(&storage_lease()),
            )
            .unwrap();
        drop(engine);
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let (capture, storage) = renewed_grants(77, "fixture.app");
        assert!(
            engine
                .next_consolidation_source(Some((root, &capture, &storage)), &[])
                .unwrap()
                .is_none()
        );
        engine
            .select_prior_observation(root, 1, &capture, &storage)
            .unwrap();
        let source = engine
            .next_consolidation_source(Some((root, &capture, &storage)), &[])
            .unwrap()
            .unwrap();
        assert_eq!(source.text, "Possibly a status badge");
        let mut revoked = storage.clone();
        revoked.grant_id = "e".repeat(32);
        assert!(
            engine
                .next_consolidation_source(Some((root, &capture, &revoked)), &[])
                .unwrap()
                .is_none()
        );
        let candidate = candidate(
            DerivedKind::Episode,
            Attribution::Synthesis,
            "Possibly a status badge",
            vec![(root, 1)],
        );
        assert!(
            engine
                .commit_consolidation(
                    engine.authority_epoch(),
                    &candidate,
                    Some(&revoked),
                    Some(&capture)
                )
                .is_err()
        );
        let id = engine
            .commit_consolidation(
                engine.authority_epoch(),
                &candidate,
                Some(&storage),
                Some(&capture),
            )
            .unwrap()
            .unwrap();
        assert!(engine.inspect_document(id).is_ok());
        drop(engine);
        let reopened = ContextEngine::open_at(&path).unwrap();
        assert!(
            reopened
                .next_consolidation_source(Some((root, &capture, &storage)), &[])
                .unwrap()
                .is_none()
        );
    }

    fn candidate(
        kind: DerivedKind,
        attribution: Attribution,
        text: &str,
        sources: Vec<(i64, i64)>,
    ) -> DerivedCandidate {
        DerivedCandidate {
            kind,
            attribution,
            text: text.into(),
            origin: None,
            sources,
        }
    }

    #[test]
    fn derived_recall_is_ranked_labeled_and_respects_clear_and_source_revision() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("I want to visit Kyoto", "Okay", false)
            .unwrap();
        let task = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Task,
                    Attribution::ExplicitObjective,
                    "I want to visit Kyoto",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        let episode = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Episode,
                    Attribution::Synthesis,
                    "Kyoto trip was discussed",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        let knowledge = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::UncertainInference,
                    "Kyoto dates are uncertain",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        let found = engine.derived_recall("Tell me about Kyoto", None).unwrap();
        assert_eq!(
            found.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![knowledge, episode, task]
        );
        assert_eq!(found[0].uncertainty, "uncertain_inference");
        assert_eq!(found[0].source_id, Some(source));
        assert_eq!(found[0].source_revision, Some(1));
        assert_eq!(found[0].sources, vec![(source, 1)]);
        assert!(
            engine
                .derived_recall("Tell me about Lisbon", None)
                .unwrap()
                .is_empty()
        );
        engine.clear_working_context().unwrap();
        assert!(
            engine
                .derived_recall("What tasks are next?", None)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            engine.derived_recall("Back to Kyoto", None).unwrap().len(),
            3
        );
        engine.correct(source, 1, "I want to visit Osaka").unwrap();
        assert!(
            engine
                .derived_recall("Back to Kyoto", None)
                .unwrap()
                .is_empty()
        );
        assert!(engine.eligible_derived(task, 1, None).unwrap().is_none());
        engine.forget(source).unwrap();
        assert!(engine.derived_recall("Kyoto", None).unwrap().is_empty());
    }

    #[test]
    fn screen_derived_recall_needs_current_grants_and_explicit_old_selection() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let root = engine
            .insert_derived(
                &DerivedCandidate {
                    kind: DerivedKind::Observation,
                    text: "Possibly a green status badge".into(),
                    attribution: Attribution::UncertainVisual,
                    origin: Some(origin(&engine)),
                    sources: Vec::new(),
                },
                Some(&storage_lease()),
            )
            .unwrap();
        let child = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::UncertainInference,
                    "Maybe the badge is healthy",
                    vec![(root, 1)],
                ),
                Some(&storage_lease()),
            )
            .unwrap();
        assert!(
            engine
                .derived_recall("status badge", None)
                .unwrap()
                .is_empty()
        );
        drop(engine);
        let mut reopened = ContextEngine::open_at(&path).unwrap();
        let (capture, storage) = renewed_grants(42, "fixture.app");
        assert!(
            reopened
                .derived_recall("status badge", Some((&capture, &storage)))
                .unwrap()
                .is_empty()
        );
        reopened
            .select_prior_observation(root, 1, &capture, &storage)
            .unwrap();
        let found = reopened
            .derived_recall("status badge", Some((&capture, &storage)))
            .unwrap();
        assert_eq!(
            found.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![root]
        );
        let child_found = reopened
            .derived_recall("badge healthy", Some((&capture, &storage)))
            .unwrap();
        assert!(child_found.iter().all(|item| item.id != child));
        assert!(
            reopened
                .derived_recall("What is on the screen?", Some((&capture, &storage)))
                .unwrap()
                .is_empty()
        );
        let mut revoked = storage.clone();
        revoked.grant_id = "e".repeat(32);
        assert!(
            reopened
                .derived_recall("status badge", Some((&capture, &revoked)))
                .unwrap()
                .is_empty()
        );
        reopened.forget(root).unwrap();
        assert!(
            reopened
                .derived_recall("badge healthy", Some((&capture, &storage)))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn roots_lineage_clear_cutoff_and_direct_index_are_bounded() {
        let mut engine = ContextEngine::transient().unwrap();
        let old = engine
            .commit_exchange("old garden objective", "reply", false)
            .unwrap();
        let root = DerivedCandidate {
            kind: DerivedKind::Observation,
            attribution: Attribution::UncertainVisual,
            text: "Possibly a green status badge".into(),
            origin: Some(origin(&engine)),
            sources: Vec::new(),
        };
        assert!(engine.insert_derived(&root, None).is_err());
        let observation = engine
            .insert_derived(&root, Some(&storage_lease()))
            .unwrap();
        assert!(
            engine
                .insert_derived(
                    &candidate(
                        DerivedKind::Knowledge,
                        Attribution::DirectUser,
                        "verified green badge",
                        vec![(observation, 1)]
                    ),
                    Some(&storage_lease())
                )
                .is_err()
        );
        let inferred = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::UncertainInference,
                    "Maybe the status is healthy",
                    vec![(observation, 1)],
                ),
                Some(&storage_lease()),
            )
            .unwrap();
        assert!(engine.implicit_current(inferred).unwrap());
        let indexed: i64 = engine
            .connection
            .query_row("SELECT count(*) FROM derived_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(indexed, 0); // No uncertain visual text enters the direct-user index.

        engine.clear_working_context().unwrap();
        assert!(engine.recent_exchanges().unwrap().is_empty());
        let later = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Episode,
                    Attribution::Synthesis,
                    "Earlier garden work",
                    vec![(observation, 1)],
                ),
                Some(&storage_lease()),
            )
            .unwrap();
        assert!(!engine.implicit_current(later).unwrap());
        let fresh = engine
            .commit_exchange("new objective", "reply", false)
            .unwrap();
        let direct = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Task,
                    Attribution::ExplicitObjective,
                    "Finish the new objective",
                    vec![(fresh, 1)],
                ),
                None,
            )
            .unwrap();
        assert!(engine.implicit_current(direct).unwrap());
        assert_eq!(
            engine
                .recent_exchanges()
                .unwrap()
                .iter()
                .map(|document| document.id)
                .collect::<Vec<_>>(),
            [fresh]
        );
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM derived_fts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert!(
            engine
                .insert_derived(
                    &candidate(
                        DerivedKind::Task,
                        Attribution::ExplicitObjective,
                        "Old objective",
                        vec![(old, 1)]
                    ),
                    None
                )
                .is_ok()
        );
    }

    #[test]
    fn correction_and_forget_deindex_and_cascade_derived_evidence() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("the valve is blue", "reply", false)
            .unwrap();
        let direct = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::DirectUser,
                    "Valve is blue",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM derived_fts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        let correction = engine.correct(source, 1, "the valve is red").unwrap();
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM derived_fts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(
            !eligible_source(
                &engine.connection,
                direct,
                1,
                None,
                None,
                &mut HashSet::new()
            )
            .unwrap()
        );
        engine.forget(source).unwrap();
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM documents WHERE id IN (?1, ?2, ?3)",
                    params![source, direct, correction],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM derived_edges", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn owner_corrected_derived_claim_invalidates_dependents_and_forget_cascades() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("valve color", "blue", false)
            .unwrap();
        let claim = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::DirectUser,
                    "Valve is blue",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        let dependent = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Episode,
                    Attribution::Synthesis,
                    "Inspect the blue valve",
                    vec![(claim, 1)],
                ),
                None,
            )
            .unwrap();
        let corrected = engine
            .correct_derived(claim, 1, "Valve is red", None)
            .unwrap();
        assert_eq!(
            engine.inspect_document(corrected).unwrap().uncertainty,
            "owner_correction"
        );
        assert!(
            engine
                .inspect_document(corrected)
                .unwrap()
                .provenance
                .contains(&format!("replaces #{claim}"))
        );
        assert!(engine.inspect_document(dependent).is_err());
        assert_eq!(
            engine.inspect_document(claim).unwrap().lifecycle,
            "superseded"
        );
        let indexed = |term: &str| -> Vec<i64> {
            engine
                .connection
                .prepare("SELECT rowid FROM derived_fts WHERE derived_fts MATCH ?1")
                .unwrap()
                .query_map([term], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert!(indexed("blue").is_empty());
        assert_eq!(indexed("red"), [corrected]);
        engine.forget(claim).unwrap();
        assert!(engine.inspect_document(corrected).is_err());
        let indexed: i64 = engine
            .connection
            .query_row(
                "SELECT count(*) FROM derived_fts WHERE derived_fts MATCH 'red'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(indexed, 0);
    }

    #[test]
    fn delete_all_resets_cutoff_documents_edges_and_indexes_atomically() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("keep nothing", "answer", false)
            .unwrap();
        let claim = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::DirectUser,
                    "Minimized fact",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        engine
            .correct_derived(claim, 1, "Corrected fact", None)
            .unwrap();
        engine
            .connection
            .execute(
                "INSERT INTO maintenance_sources(source_id, source_revision) VALUES (?1, 1)",
                [source],
            )
            .unwrap();
        engine.clear_working_context().unwrap();
        assert!(
            engine
                .connection
                .query_row("SELECT clear_cutoff FROM context_meta", [], |row| row
                    .get::<_, i64>(0))
                .unwrap()
                > 0
        );
        engine.delete_all().unwrap();
        for table in [
            "documents",
            "document_fts",
            "derived_fts",
            "derived_edges",
            "observation_reuse",
            "maintenance_sources",
        ] {
            let count: i64 = engine
                .connection
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(count, 0, "{table} was not emptied");
        }
        let cutoff: i64 = engine
            .connection
            .query_row("SELECT clear_cutoff FROM context_meta", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(cutoff, 0);
        assert!(engine.recent_exchanges().unwrap().is_empty());
    }

    #[test]
    fn failed_delete_all_rolls_back_primary_and_index_removal() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("rollback source", "answer", false)
            .unwrap();
        engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::DirectUser,
                    "Rollback claim",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        engine.connection.execute_batch(
            "CREATE TEMP TRIGGER fail_delete BEFORE DELETE ON documents BEGIN SELECT RAISE(ABORT, 'injected delete failure'); END"
        ).unwrap();
        assert!(engine.delete_all().is_err());
        assert_eq!(engine.list_page(None).unwrap().0.len(), 2);
        let document_index: i64 = engine
            .connection
            .query_row("SELECT count(*) FROM document_fts", [], |row| row.get(0))
            .unwrap();
        let derived_index: i64 = engine
            .connection
            .query_row("SELECT count(*) FROM derived_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!((document_index, derived_index), (1, 1));
        engine
            .connection
            .execute_batch("DROP TRIGGER fail_delete")
            .unwrap();
    }

    #[test]
    fn rejected_write_rolls_back_replacement_and_bad_root_metadata() {
        let mut engine = ContextEngine::transient().unwrap();
        let source = engine
            .commit_exchange("a direct fact", "reply", false)
            .unwrap();
        let original = candidate(
            DerivedKind::Knowledge,
            Attribution::DirectUser,
            "A direct fact",
            vec![(source, 1)],
        );
        let id = engine.insert_derived(&original, None).unwrap();
        let before = primary_rows(&engine.connection);
        let index_before: i64 = engine
            .connection
            .query_row("SELECT count(*) FROM derived_fts", [], |row| row.get(0))
            .unwrap();
        let invalid = candidate(
            DerivedKind::Knowledge,
            Attribution::DirectUser,
            "Changed fact",
            vec![(source, 2)],
        );
        assert!(engine.replace_derived(id, 1, &invalid, None).is_err());
        assert_eq!(primary_rows(&engine.connection), before);
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM derived_fts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            index_before
        );

        let mut bad_origin = origin(&engine);
        bad_origin.capture_grant_id = "not-a-grant".into();
        let bad_root = DerivedCandidate {
            kind: DerivedKind::Observation,
            text: "Possibly a status indicator".into(),
            attribution: Attribution::UncertainVisual,
            origin: Some(bad_origin),
            sources: Vec::new(),
        };
        assert!(
            engine
                .insert_derived(&bad_root, Some(&storage_lease()))
                .is_err()
        );
        assert_eq!(primary_rows(&engine.connection), before);
    }

    #[test]
    fn malformed_v7_origin_and_reuse_are_rejected_without_rewriting_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let root = DerivedCandidate {
            kind: DerivedKind::Observation,
            text: "Possibly a status indicator".into(),
            attribution: Attribution::UncertainVisual,
            origin: Some(origin(&engine)),
            sources: Vec::new(),
        };
        let id = engine
            .insert_derived(&root, Some(&storage_lease()))
            .unwrap();
        engine.connection.execute(
            "UPDATE documents SET payload = json_set(payload, '$.origin.capture_grant_id', 'bad') WHERE id = ?1",
            [id],
        ).unwrap();
        drop(engine);
        let before = std::fs::read(&path).unwrap();
        assert!(ContextEngine::open_at(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);

        let connection = Connection::open(&path).unwrap();
        connection.execute("UPDATE documents SET payload = json_set(payload, '$.origin.capture_grant_id', ?1) WHERE id = ?2", params!["a".repeat(32), id]).unwrap();
        connection.execute("INSERT INTO observation_reuse(observation_id, grant_id, grant_epoch, app_id, window_id, expires_at) VALUES (?1, ?2, 1, 'wrong.app', 42, '2027-01-01T00:00:00.000Z')", params![id, "c".repeat(32)]).unwrap();
        drop(connection);
        let before = std::fs::read(&path).unwrap();
        assert!(ContextEngine::open_at(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);

        let connection = Connection::open(&path).unwrap();
        connection
            .execute("DELETE FROM observation_reuse", [])
            .unwrap();
        connection
            .execute(
                "UPDATE context_meta SET clear_cutoff = 1000, generation = 1",
                [],
            )
            .unwrap();
        drop(connection);
        let before = std::fs::read(&path).unwrap();
        assert!(ContextEngine::open_at(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn derived_index_rebuilds_from_eligible_minimized_text() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let source = engine
            .commit_exchange("direct owner evidence", "reply", false)
            .unwrap();
        let id = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::DirectUser,
                    "Minimized direct evidence",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        engine
            .connection
            .execute("DELETE FROM derived_fts WHERE rowid = ?1", [id])
            .unwrap();
        drop(engine);
        let reopened = ContextEngine::open_at(&path).unwrap();
        let indexed: String = reopened
            .connection
            .query_row(
                "SELECT text FROM derived_fts WHERE rowid = ?1",
                [id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(indexed, "Minimized direct evidence");
        assert_eq!(
            reopened
                .connection
                .query_row("SELECT count(*) FROM derived_fts", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn v7_upgrade_repairs_stale_index_and_preserves_consumed_source() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let source = engine
            .commit_exchange("ancient garden", "reply", false)
            .unwrap();
        let claim = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Knowledge,
                    Attribution::DirectUser,
                    "Garden note",
                    vec![(source, 1)],
                ),
                None,
            )
            .unwrap();
        engine
            .connection
            .execute("DELETE FROM derived_fts WHERE rowid = ?1", [claim])
            .unwrap();
        engine
            .connection
            .execute_batch("DROP TABLE chat_lifecycle; DROP TABLE chat_exchanges; DROP TABLE chat_state; DROP TABLE chats")
            .unwrap();
        // Recreate the exact older document table before exercising the v7
        // upgrade. A version number alone cannot describe a v9 table.
        engine
            .connection
            .execute_batch("ALTER TABLE documents RENAME TO documents_v9")
            .unwrap();
        engine.connection.execute_batch(V8_SCHEMA).unwrap();
        engine.connection.execute_batch(EXPIRY_COLUMN).unwrap();
        engine.connection.execute(
            "INSERT INTO documents (id, kind, created_at, updated_at, scope, source, revision, lifecycle, tool_backed, payload, expires_at) SELECT id, kind, created_at, updated_at, scope, source, revision, lifecycle, tool_backed, payload, expires_at FROM documents_v9",
            [],
        ).unwrap();
        engine
            .connection
            .execute_batch("DROP TABLE documents_v9")
            .unwrap();
        engine.connection.execute_batch(INDEX).unwrap();
        engine
            .connection
            .execute_batch("DROP TABLE maintenance_sources; PRAGMA user_version = 7")
            .unwrap();
        drop(engine);
        let mut migrated = ContextEngine::open_at(&path).unwrap();
        assert_eq!(database_version(&migrated.connection).unwrap(), VERSION);
        assert_eq!(
            migrated
                .connection
                .query_row(
                    "SELECT count(*) FROM derived_fts WHERE rowid = ?1",
                    [claim],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        assert!(
            migrated
                .next_consolidation_source(None, &[])
                .unwrap()
                .is_none()
        );
        migrated.forget(claim).unwrap();
        drop(migrated);
        let mut reopened = ContextEngine::open_at(&path).unwrap();
        assert!(
            reopened
                .next_consolidation_source(None, &[])
                .unwrap()
                .is_none()
        );
        reopened.delete_all().unwrap();
        drop(reopened);
        let cleared = ContextEngine::open_at(&path).unwrap();
        assert!(
            cleared
                .next_consolidation_source(None, &[])
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn observation_count_retention_cascades_to_its_derived_child() {
        let mut engine = ContextEngine::transient().unwrap();
        let root = DerivedCandidate {
            kind: DerivedKind::Observation,
            text: "Possibly an indicator".into(),
            attribution: Attribution::UncertainVisual,
            origin: Some(origin(&engine)),
            sources: Vec::new(),
        };
        let first = engine
            .insert_derived(&root, Some(&storage_lease()))
            .unwrap();
        let child = engine
            .insert_derived(
                &candidate(
                    DerivedKind::Episode,
                    Attribution::Synthesis,
                    "Uncertain episode",
                    vec![(first, 1)],
                ),
                Some(&storage_lease()),
            )
            .unwrap();
        for _ in 0..MAX_OBSERVATIONS {
            engine
                .insert_derived(&root, Some(&storage_lease()))
                .unwrap();
        }
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM documents WHERE kind = 'observation'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            MAX_OBSERVATIONS
        );
        assert_eq!(
            engine
                .connection
                .query_row(
                    "SELECT count(*) FROM documents WHERE id IN (?1, ?2)",
                    params![first, child],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        assert_eq!(
            engine
                .connection
                .query_row("SELECT count(*) FROM derived_edges", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn v6_upgrade_rolls_back_then_preserves_primary_bytes_ids_and_cutoff() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut connection = Connection::open(&path).unwrap();
        create_schema_for_version(&mut connection, PREVIOUS_VERSION).unwrap();
        let maximum = "x".repeat(MAX_REQUEST_BYTES);
        for (request, tool_backed) in [
            ("first", 0),
            ("deleted", 0),
            (maximum.as_str(), 0),
            ("tool request", 1),
        ] {
            let payload =
                serde_json::to_string(&ExchangePayload::new(request, "answer").unwrap()).unwrap();
            connection.execute("INSERT INTO documents(kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('exchange', 'normal', 'user_turn', 1, 'active', ?1, ?2)", params![tool_backed, payload]).unwrap();
        }
        connection
            .execute("DELETE FROM documents WHERE id = 2", [])
            .unwrap();
        let correction =
            serde_json::to_string(&CorrectionPayload::new(1, "corrected first request").unwrap())
                .unwrap();
        connection
            .execute(
                "UPDATE documents SET lifecycle = 'superseded' WHERE id = 1",
                [],
            )
            .unwrap();
        connection.execute("INSERT INTO documents(kind, scope, source, revision, lifecycle, tool_backed, payload) VALUES ('correction', 'normal', 'user_correction', 2, 'active', 0, ?1)", [correction]).unwrap();
        connection.execute("UPDATE documents SET created_at = '2026-01-01T00:00:00.000Z', updated_at = '2026-01-01T00:00:00.000Z' WHERE id IN (1, 3)", []).unwrap();
        let before_rows = primary_rows(&connection);
        let before_bytes = std::fs::read(&path).unwrap();
        assert!(
            upgrade_v6_steps(&mut connection, || Err(io::Error::other(
                "injected migration failure"
            )))
            .is_err()
        );
        assert_eq!(database_version(&connection).unwrap(), PREVIOUS_VERSION);
        drop(connection);
        assert_eq!(std::fs::read(&path).unwrap(), before_bytes);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut engine = ContextEngine::open_at(&path).unwrap();
        let after_rows = primary_rows(&engine.connection);
        assert_eq!(after_rows, before_rows);
        assert_eq!(database_version(&engine.connection).unwrap(), VERSION);
        assert_eq!(
            engine
                .connection
                .query_row("SELECT clear_cutoff FROM context_meta", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        engine.clear_working_context().unwrap();
        assert!(engine.recent_exchanges().unwrap().is_empty());
        let cutoff: i64 = engine
            .connection
            .query_row("SELECT clear_cutoff FROM context_meta", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(cutoff, 5);
        drop(engine);
        let mut reopened = ContextEngine::open_at(&path).unwrap();
        assert_eq!(database_version(&reopened.connection).unwrap(), VERSION);
        assert!(reopened.recent_exchanges().unwrap().is_empty());
        let fresh = reopened
            .commit_exchange("after clear", "reply", false)
            .unwrap();
        assert_eq!(
            reopened
                .recent_exchanges()
                .unwrap()
                .iter()
                .map(|document| document.id)
                .collect::<Vec<_>>(),
            [fresh]
        );
    }
}

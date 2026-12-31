# 03 — Source identity and stale-knowledge invalidation

## Outcome and Rust concept

The selected project's existing `memory.db` can identify a documentation or authorized source-code revision and link later knowledge to it. When source bytes, root identity or availability change, dependent knowledge stops appearing in recall before refresh. This slice teaches transactional migrations and provenance: a derived record is useful only while its source remains current.

## Read set and ownership

Require accepted [02](02-documentation-map.md). Read [CONTEXT.md](../../../CONTEXT.md), [MEMORY.md](../../../MEMORY.md), [CONFIG.md](../../../CONFIG.md), [PROJECTS.md](../../../PROJECTS.md), current `src/context/engine.rs` (Ctrl+F `const SCHEMA_VERSION` or the current version declaration), `src/context/engine/derived.rs` (Ctrl+F `derived_edges` and `insert_derived`), registry re-link and memory controls. One engine/schema writer owns this boundary; do not overlap another migration.

## Data and lifecycle contract

- Extend the **same versioned context engine** with bounded project source metadata for docs and code: normalized relative path, confirmed project/root identity, content fingerprint, source revision, supporting span, observed/last-checked time, size/truncation and availability. No raw file body, second DB or general-brain source index. Source IDs and fact edges are brain-local.
- Choose the smallest schema representation compatible with existing document IDs, evidence edges, FTS and correction/forget. Document the choice before editing. A known old schema migrates transactionally with count/content/ID validation and rollback; unknown or corrupt schemas fail closed. Use private backups in disposable migration fixtures and document safe real-profile backup steps for a later authorized install.
- On changed bytes, missing file, re-link, source deletion or explicit forget, atomically mark dependent facts stale or remove them from eligible recall/FTS. Preserve inspectable provenance where allowed; owner correction remains distinguishable from the obsolete source claim. A hash of a bounded prefix must never imply full-file freshness when the source was truncated.
- Recheck source/root identity before a fact enters prompt assembly and before a refresh commit. A stale queued model result, project switch, private turn or concurrent file replacement cannot revive old facts. Keep source metadata bounded and prune orphaned entries without losing active dependencies.

## Checks and boundary

Fixture-migrate supported general and A/B stores with existing exchanges, owner notes, corrections and derived records; verify byte/ID continuity and rollback on injected failures. Assert same-content no-op, changed/missing/re-linked source invalidation, symlink/swap rejection, duplicate integer IDs across brains, correction/forget propagation, restart persistence and no cross-brain recall. Exercise the actual prompt retrieval path, not only a direct SQL query. Stop on data loss, stale prompt evidence or invalid rollback.

Record the schema version and migration evidence. Commit an accepted boundary as `project knowledge 03: track document provenance in project brains`. No model extraction begins before this gate passes.

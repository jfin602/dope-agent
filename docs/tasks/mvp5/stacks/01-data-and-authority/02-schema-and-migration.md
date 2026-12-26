# S1-P2 — document schema and v1 migration

Status: prepared, not executed. Run only after S1-P1's contract, receipt and commit are accepted and direct implementation is authorized; otherwise teach the learner one bounded schema exercise and wait for their attempt.

## Prompt

Read `AGENTS.md`, all MVP 5 product contracts named in the [Stack 1 index](README.md), the [grand orchestrator](../../GRAND-ORCHESTRATOR.md), S1-P1's `contract.md` and receipt, and current source. Inspect `src/memory.rs` (Ctrl+F `const SCHEMA` and `pub(crate) fn open_at`) and `src/config.rs` (Ctrl+F `pub(crate) fn start_memory`). Implement **only** the accepted document envelope, validation, schema version and transactional v1 migration. Reuse bundled rusqlite, existing Serde and the current private path checks. Add relational metadata and a versioned bounded payload as justified by the contract; check SQLite JSON/FTS5 capabilities, but leave retrieval/index behavior for Stack 2.

Migrate known v1 `exchanges` rows without changing their stable IDs, source ordering, UTC timestamps, complete prompt/answer bytes or `tool_backed` markers. Preserve existing 500-pair retention semantics and list/delete identity. Reject unknown, unversioned nonempty, corrupt or unsafe stores. Keep rollback journal unless measured evidence supports a later change. Do not silently reset, truncate, substitute an in-memory store or touch the owner's live `memory.db`. Document the private backup/recovery procedure before any future live migration.

## Acceptance and boundary

Use isolated temporary agent homes and synthetic v1 fixtures with ID gaps, tied timestamps, tool-backed rows, maximum accepted sizes and invalid rows. Compare pre/post IDs and every legacy field exactly, reopen the migrated file, and exercise list/delete identity. Inject a migration failure and verify the v1 schema/data/version remain intact. Check unsupported version, unexpected schema, unsafe permissions/symlinks and corruption failures. Report actual SQLite capabilities and test commands. Run focused tests, compile the affected targets and `make verify` only if appropriate; never run against the real agent home.

Write `docs/tasks/mvp5/qualification/stack-01-p02.md` with exact commands, results, version/capability findings and limits. Review readability, comments and migration recovery paths. Stage only this prompt's source/tests/docs/receipt; commit the accepted boundary as `MVP5 S1 P2: migrate v1 context records`. Stop on any data-preservation or safety failure. Do not start S1-P3 in this run.

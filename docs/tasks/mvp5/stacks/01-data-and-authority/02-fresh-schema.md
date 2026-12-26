# S1-P2 — fresh document schema and legacy-file rejection

Status: prepared, not executed. Run only after S1-P1's contract, receipt and commit are accepted and direct implementation is authorized; otherwise teach the learner one bounded schema exercise and wait for their attempt. The owner released v1 data, IDs and five-exchange behavior as disposable placeholders.

## Prompt

Read `AGENTS.md`, all MVP 5 product contracts named in the [Stack 1 index](README.md), the [grand orchestrator](../../GRAND-ORCHESTRATOR.md), S1-P1's `contract.md` and receipt, and current source. Inspect `src/memory.rs` (Ctrl+F `const SCHEMA` and `pub(crate) fn open_at`) and `src/config.rs` (Ctrl+F `pub(crate) fn start_memory`). Implement **only** the accepted fresh document envelope, payload validation, schema version and transactional creation. Reuse bundled rusqlite, existing Serde and private path checks. Add relational metadata and a bounded versioned payload as justified by the contract; check SQLite JSON/FTS5 capabilities, but leave retrieval/index behavior for Stack 2.

Choose and test explicit initial payload and record limits; the v1 500-pair rule is not binding. Use a new schema version and stable IDs within the new store. Reject v1, unknown, unversioned nonempty, corrupt and unsafe stores unchanged. Keep rollback journal unless measured evidence supports a later change. Do not silently reset, truncate, substitute an in-memory store or touch the owner's live `memory.db`. Document the private backup and explicit retirement procedure needed before any future live replacement.

## Acceptance and boundary

Use isolated temporary agent homes and synthetic **new-store** fixtures with maximum accepted sizes and invalid rows. Reopen and compare new document IDs and payloads. Inject a creation or commit failure and verify rollback. Use separate synthetic v1 fixtures only to prove rejection leaves their schema, data and version untouched. Check unsupported version, unexpected schema, unsafe permissions/symlinks and corruption failures. Report actual SQLite capabilities and test commands. Run focused tests, compile affected targets and `make verify` only if appropriate; never run against the real agent home.

Write `docs/tasks/mvp5/qualification/stack-01-p02.md` with exact commands, results, version/capability findings and limits. Review readability, comments and legacy rejection/recovery paths. Stage only this prompt's source/tests/docs/receipt; commit the accepted boundary as `MVP5 S1 P2: create fresh context store`. Stop on any rollback or safety failure. Do not start S1-P3 in this run.

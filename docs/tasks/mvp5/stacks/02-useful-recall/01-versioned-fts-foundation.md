# S2-P1 — versioned FTS foundation

Status: prepared, not executed. The [Stack 2 orchestrator](ORCHESTRATOR.md) authorizes this and the later Stack 2 boundaries when invoked.

## Prompt

Read `AGENTS.md`, the [Stack 2 index](README.md), [Stack 1 contract](../01-data-and-authority/contract.md), S1-P2 through P4 receipts, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/TOOLS.md` and current source. Inspect `src/context/engine.rs` (Ctrl+F `const VERSION`, `fn validate_existing`, `pub(crate) fn commit_exchange`, `pub(crate) fn forget`). The current exact version-5 schema fingerprint accepts only active exchange rows. Add the smallest explicit **version-5-to-next-version** upgrade needed for a validated lifecycle state, nullable expiry metadata and a rebuildable FTS5 index. Keep scope `normal` until topic routing arrives in P6. Preserve all version-5 IDs, timestamps, request/answer payload bytes, tool classifications and existing private-file protections. Continue rejecting v1 and unknown files unchanged; do not treat this as a v1 migration.

Index only policy-eligible, bounded **user-authored request text** initially. Assistant answers are claims and can quote selected files; do not silently promote or index them as user facts. Keep FTS derived from primary documents and consistent with insert, retention, forget and future lifecycle changes. Make the index rebuildable with a validated, transactional recovery path. Extend exact schema validation to account for the new index and its SQLite objects without accepting arbitrary extra schema. Use the same schema/upgrade path for disk and `:memory:`; private instances remain isolated. Keep rollback journal and one authority.

## Acceptance and boundary

Use only isolated version-5 fixtures produced from the accepted Stack 1 schema. Include ID gaps, tied timestamps, tool-backed exchanges, Unicode text, maximum payloads and a deleted ID. After upgrade/reopen, compare every primary field exactly and verify stable IDs. Test lexical/exact search, index rebuild, insert/retention/forget consistency, malformed index/schema, injected migration failure and unchanged v1 rejection. The failed upgrade must leave version-5 data and schema intact. Show that assistant-only claims and private-turn text are absent from the **normal/durable** index and later normal prompts; a private disposable engine may index its own turn only until it is dropped. Record the new version and bundled FTS5 capability. Run focused tests and proportionate source verification; do not open the owner's real database.

Write `docs/tasks/mvp5/qualification/stack-02-p01.md` with exact results and limitations. Commit only this boundary's source/tests/docs/receipt as `MVP5 S2 P1: add versioned FTS foundation`. If the upgrade or privacy gate fails, repair it before continuing; do not start S2-P2 on a partial index.

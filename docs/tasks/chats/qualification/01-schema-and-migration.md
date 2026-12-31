# Chats 01 — schema and legacy migration

Status: **source PASS**, 2026-12-31. Base: `00bc3b88971c1dd6ea298a598cf1daad81b6200a` on `main`. Head: the `chats 01: add chat identity and migrate eligible history` commit containing this receipt on `codex/chats-transcripts`. Worktree: `/home/jfin/.codex/worktrees/chats-transcripts/dope-agent`; the owner checkout was clean and was not edited.

## Observed starting interfaces and risks

- `ContextEngine` started at schema 11, accepted v1 and v5–v11, and used one `documents` table per brain. `commit_exchange` inserted a normal exchange and FTS row, then pruned the oldest pairs after 500; `check_payload_budget` capped encoded payloads at 112 MiB. That pruning remains until boundary 04, so this boundary does **not** claim dependable complete transcripts.
- `document_fts` and `derived_fts` are rebuildable indexes. `derived_edges`, `maintenance_sources`, revision checks and `delete_subtree` govern descendants; no transcript payload table existed. `recent_exchanges`, `project_activity`, `search_recall` and `derived_recall` still select context without a chat filter. Boundary 03 owns that filter.
- `BrainRouter::admit` captures a brain ID, epoch, engine and grants in a `BrainLease`; its in-flight count blocks project switches until work settles. `ReasoningLease` enters `Settling` when provider transport began but completion is unconfirmed. A chat switch must honor both fences in boundary 02.
- `src/ipc.rs` admits legacy Ask, selected-file, scoped text/stream, private and grounded stream variants. The CLI uses `Request::Ask`/selected-file/private; the Slint text and finalized voice submission uses `ScopedAskStream` with the visible brain and epoch. Private Ask uses a transient engine. The Projects page and selected-brain Memory controls already exist; no Chats control or exporter exists. `src/tools/write.rs` has a private temporary-file and no-overwrite pattern to examine for boundary 06.
- Project selection validates the registered brain read-only, opens that project's own database, verifies its root, and publishes a new epoch only after preflight. General persistence off starts with `ContextEngine::transient` and does not create `memory.db`.

## Change and assertions

Schema 12 adds bounded chat metadata, one active chat state and a one-to-one exchange membership table inside each existing brain. A new store gets `New chat`. Surviving normal exchanges in a recognized old store receive one `Earlier conversation` chat in ID order; its `legacy_unknown` completeness state avoids claiming that previously pruned rows can be recovered. Exchange payloads, integer IDs, revisions, corrections, derived rows and FTS content are not rewritten by the v11→v12 step. New commits attach membership in the same transaction. Malformed membership fails validation on open. No IPC or UI chat management is exposed yet.

The full v1 or v5–v11 upgrade chain now shares an outer SQLite rollback boundary. Positive fixtures assert exact primary rows before and after migration, same exchange IDs and one membership, search/derived continuity, reopen idempotence, and independent General/A/B files with duplicate integer IDs. Negative fixtures inject failure after the last upgrade step, check original version/schema/rows, and reject a missing membership. Existing tests reject unknown/corrupt schemas and confirm General persistence-off creates no agent-home database.

## Commands and evidence

- `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target cargo test context::engine::tests -- --quiet`: passed after fixture corrections (32 tests before the final supported-version fixture).
- `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target cargo test context::engine::tests::every_supported_document_version_backfills_one_chat_without_rewriting_rows -- --quiet`: passed for v6–v11; the existing v1 and v5 fixtures cover those distinct schemas.
- `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target make verify`: formatting, all-target check, strict Clippy and 420 passed/9 ignored. An earlier full run hit the unrelated one-second maintenance timing assertion; its targeted rerun passed, and the subsequent full gate passed.
- `git diff --check`: passed before staging. Tests used disposable SQLite files and fake/local source paths; no real profile, project brain, installed service, device or model was opened.

Evidence tier: source/fixture PASS. Native Slint, loaded-model, physical voice, disposable installed and owner-installed behavior remain **OPEN**. Boundaries 02–07 remain unimplemented. The current 500-pair pruning and automatic unfiltered context selection make chat transcripts and isolation unavailable to users at this boundary.

# S1-P1 — baseline and lifecycle contract

Status: prepared, not executed. This is a **documentation-only** boundary. Run only when the owner asks to begin Stack 1; preparing this file is not implementation authorization.

## Prompt

Act as the Dope Agent Rust instructor and MVP 5 boundary owner. Read `AGENTS.md`, `docs/PRINCIPLES.md`, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/CONFIG.md`, `docs/TOOLS.md`, `docs/VOICE.md`, `docs/COURSE.md`, `docs/tasks/mvp5/ROADMAP.md`, `docs/tasks/mvp5/GRAND-ORCHESTRATOR.md`, this Stack 1 index and the current source. Respect the learner's code ownership. Do not implement the schema, migrate a database or run later prompts.

Trace the actual current flow for text Ask, streamed voice Ask, cancellation, successful save, startup restore, memory list and memory delete. Start in `src/memory.rs` (Ctrl+F `pub(crate) fn save_exchange`), `src/context/agent_context.rs` (Ctrl+F `pub(crate) struct AgentContext`), `src/config.rs` (Ctrl+F `pub(crate) fn start_memory`), `src/inference/mod.rs` (Ctrl+F `if persistable && config.memory_enabled`) and `src/ipc.rs` (Ctrl+F `Request::Ask`). Verify every claim against this checkout; record any divergence from docs.

Create `docs/tasks/mvp5/stacks/01-data-and-authority/contract.md` as a compact, maintainable design note with:

1. A current-state sequence from trusted request through bounded prompt, model/tool work, cancellation check, durable commit, working-history update and reply. Identify exactly where two authorities exist today and where locks are held.
2. A v1-to-document field map for `id`, `created_at`, complete `user_message`, complete `final_answer` and `tool_backed`. State document kind, source/provenance, payload version, stable ID rule and deterministic ordering for tied timestamps. Mark which data is authoritative and which indexes or projections are rebuildable.
3. A lifecycle table for successful ordinary turns, informational denied/failed-action turns, cancelled/failed turns, persistence-disabled normal turns and private turns. Resolve how session-only informational turns remain available during the daemon session **inside the one engine** without being durable successful exchanges or a second mutable transcript. If the existing behavior must change, state the user-visible effect and why.
4. A minimal engine ownership/API sketch in prose: normal open mode, private isolated mode, snapshot read, eligible completed-turn commit, list/delete and startup migration. Keep prompt construction immutable and stateless; no database lock may span inference, capture, audio or approval waits.
5. A failure and recovery contract: v1 validation, transactional rollback, unknown version rejection, safe private backup/recovery choice before live migration, no real-store fixture access, and explicit errors instead of silent fallback. Retain the locked path and default-disabled persistence.

Keep decisions consistent with one SQLite document-relational authority, no independent `AgentContext` history after cutover, the existing tool-backed exclusions, and no raw tool/media persistence. Note unresolved choices as blocking questions rather than hiding them in implementation. Reconcile product docs only if the approved design itself changes; do not update historical qualification claims.

## Acceptance and boundary

Review the note against current source and contracts. The field map must account for every v1 field and stable list/delete ID; the lifecycle table must distinguish durable success from session-only and private data; the migration failure path must leave v1 untouched. No compiler or live gate is implied by this documentation task. Record the review and any remaining blockers in `docs/tasks/mvp5/qualification/stack-01-p01.md`, without private payloads.

Stage only the contract note, directly necessary doc corrections and receipt. Commit the accepted documentation boundary as `MVP5 S1 P1: define context lifecycle contract`. If a blocking design question remains, record it and stop without a completion commit. Do not start S1-P2 in this run.

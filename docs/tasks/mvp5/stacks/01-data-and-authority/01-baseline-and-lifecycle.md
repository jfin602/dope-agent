# S1-P1 — baseline and lifecycle contract

Status: documentation boundary reviewed in [the S1-P1 receipt](../../qualification/stack-01-p01.md). This prompt records what was requested; its accepted decisions are in [contract.md](contract.md). Preparing it was not implementation authorization.

## Prompt

Act as the Dope Agent Rust instructor and MVP 5 boundary owner. Read `AGENTS.md`, `docs/PRINCIPLES.md`, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/CONFIG.md`, `docs/TOOLS.md`, `docs/VOICE.md`, `docs/COURSE.md`, `docs/tasks/mvp5/ROADMAP.md`, `docs/tasks/mvp5/GRAND-ORCHESTRATOR.md`, this Stack 1 index and the current source. Respect the learner's code ownership. Do not implement the schema, migrate a database or run later prompts.

Trace the actual current flow for text Ask, streamed voice Ask, cancellation, successful save, startup restore, memory list and memory delete. Start in `src/memory.rs` (Ctrl+F `pub(crate) fn save_exchange`), `src/context/agent_context.rs` (Ctrl+F `pub(crate) struct AgentContext`), `src/config.rs` (Ctrl+F `pub(crate) fn start_memory`), `src/inference/mod.rs` (Ctrl+F `if persistable && config.memory_enabled`) and `src/ipc.rs` (Ctrl+F `Request::Ask`). Verify every claim against this checkout; record any divergence from docs.

Create `docs/tasks/mvp5/stacks/01-data-and-authority/contract.md` as a compact, maintainable design note. The owner clarified during S1-P1 that v1 data, IDs and the five-exchange behavior are disposable placeholders. Reconcile the approved forward-looking docs and prompts with that decision; leave historical source descriptions and receipts intact. The note must cover:

1. A current-state sequence from trusted request through bounded prompt, model/tool work, cancellation check, durable commit, working-history update and reply. Identify exactly where two authorities exist today and where locks are held.
2. A clear disposition for all v1 fields (`id`, `created_at`, `user_message`, `final_answer`, `tool_backed`) and a fresh document envelope: kind, source/provenance, payload version, new stable ID rule and deterministic ordering. Mark which new data is authoritative and which indexes or projections are rebuildable.
3. A lifecycle table for successful ordinary turns, informational denied/failed-action turns, cancelled/failed turns, persistence-disabled normal turns and private turns. Decide whether and how session-only informational turns enter the new engine without becoming durable successes or a second mutable transcript.
4. A minimal engine ownership/API sketch in prose: new-store open, private isolated mode, snapshot read, eligible completed-turn commit and new inspect/forget controls. Keep prompt construction immutable and stateless; no database lock may span inference, capture, audio or approval waits.
5. A failure and recovery contract: transactional new-schema creation, explicit legacy/unknown-version rejection without alteration, a private backup and operator-retirement choice before live replacement, no real-store fixture access, and explicit errors instead of silent fallback. Retain the locked path and default-disabled persistence.

Keep decisions consistent with one SQLite document-relational authority, no independent `AgentContext` history after cutover, tool-backed exclusions, and no raw tool/media persistence. Note unresolved choices as blocking questions rather than hiding them in implementation. Do not update historical qualification claims.

## Acceptance and boundary

Review the note against current source and contracts. The field disposition must cover every v1 field; the lifecycle table must distinguish durable success, informational outcomes and private data; legacy-file rejection must leave v1 untouched. No compiler or live gate is implied by this documentation task. Record the review and any remaining blockers in `docs/tasks/mvp5/qualification/stack-01-p01.md`, without private payloads.

Stage only the contract note, directly necessary doc corrections and receipt. Commit the accepted documentation boundary as `MVP5 S1 P1: define context lifecycle contract`. If a blocking design question remains, record it and stop without a completion commit. Do not start S1-P2 in this run.

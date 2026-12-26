# S2-P4 — correction lifecycle

Status: prepared, not executed. Continue automatically from accepted S2-P3 under the [whole-stack authorization](ORCHESTRATOR.md). This is the engine and provenance boundary; P5 exposes owner controls before P6 activity work.

## Prompt

Read the Stack 2 index, orchestrator, S2-P1 through P3 receipts, `docs/MEMORY.md`, `docs/CONTEXT.md`, `docs/TOOLS.md` and current source. Inspect `src/context/engine.rs` (Ctrl+F `pub(crate) fn forget` and the new retrieval method) and the snapshot builder. Add the smallest typed, validated **user-authored correction** document and provenance edge inside the same engine. If the exact schema fingerprint changes, use an explicit transactional version upgrade that preserves all existing new-store documents. Do not expose a new model-facing tool, IPC command or broad UI in this boundary.

Keep original exchange text attributable; do not silently rewrite it into a user fact. A correction has a source ID, bounded replacement claim, revision and supersession relationship. Old contradictory evidence becomes ineligible for normal retrieval and prompt use; index the eligible user-authored correction text with its own source label, never as a verified observation. Forget transactionally invalidates its target and dependent correction/index entries. Provide a version or epoch check for candidates waiting to be assembled; an immutable prompt already sent to a provider cannot be withdrawn. Keep expiry distinct from explicit forget. No automatic fact extraction, model-generated correction or activity projection is authorized here.

## Acceptance and boundary

Isolated engine and fake-provider tests must show correction provenance and revision; old claim absent from new retrieval and next provider prompt; eligible correction present with a user-authored label; source forget invalidating dependent correction and FTS; stale candidate awaiting assembly rejected; expiry distinct from forget; failed correction/forget transaction leaving prior context unchanged; private absence; and reopen consistency. Use only temporary databases. The user-facing approval and IPC tests belong to P5.

Write `docs/tasks/mvp5/qualification/stack-02-p04.md`. Commit only this boundary's files and receipt as `MVP5 S2 P4: add correction provenance and invalidation`. Stop if correction or forget can resurrect stale evidence; otherwise continue to S2-P5.

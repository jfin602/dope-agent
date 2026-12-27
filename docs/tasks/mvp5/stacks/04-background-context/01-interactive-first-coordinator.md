# S4-P1 — interactive-first coordinator

Status: prepared, not executed. The [Stack 4 orchestrator](ORCHESTRATOR.md) authorizes P1–P8 when invoked.

## Prompt

Read the [Stack 4 index](README.md), Stack 3 P5 receipt, `docs/CONTEXT.md`, `docs/VOICE.md` and current source. Inspect `src/inference/mod.rs` (Ctrl+F `fn ask_selected_inner` and `pub(crate) fn turn_status`) and `src/inference/provider.rs` (Ctrl+F `pub(super) fn complete`). Reuse the existing ordered turn and synchronous workers to admit one configured reasoning-model request at a time. Add only the coordinator state needed for interactive text/finalized voice priority, lower-priority observation and lowest-priority consolidation. Interactive admission blocks new background work immediately. Bound queued jobs, in-flight unit time and retry/backoff; expose counts and settlement status without prompt text.

Do not infer that transport abort killed the model backend. If a background request is cancelled but settlement is unknown, keep the lane in an explicit settling state until a safe observed boundary; a bounded timeout may report the provider unavailable but must not release the lane for a competing Ask. Yield maintenance between units. Replace the current long-held `TURN_LOCK` around `ask_selected_inner` and `grounded_ask_stream` with short admission/commit critical sections or equivalent single-owner worker sequencing. No mutex or database transaction may span provider/capture I/O, audio, approval or client-status waits. Preserve turn ordering and approval/cancellation ownership while making that change. No event capture, derived record or new model instance is in P1.

## Acceptance and boundary

Fake workers/providers deterministically test interactive arrival before background start, during a bounded unit, cancellation success and transport uncertainty, queue full, retry/backoff, shutdown and voice/text equal priority. Assert ordered exchange commits, single-owner approval, cancellation and no long-held turn mutex while a fake provider or status wait is blocked. No background job may block a ready interactive Ask behind a queued lower-priority job; an already running unit's bounded finish/settling time must be reported honestly. Existing interactive cancellation and tool approvals stay intact. Measure fixture queue depth and wait time; no live latency claim.

Write `docs/tasks/mvp5/qualification/stack-04-p01.md`. Commit only this boundary as `MVP5 S4 P1: prioritize interactive reasoning`. Stop on competing model requests or false settlement; otherwise continue to P2.

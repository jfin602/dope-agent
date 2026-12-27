# S5-P1 — baseline and gate map

Status: prepared, not executed. The [Stack 5 orchestrator](ORCHESTRATOR.md) authorizes P1–P10 when invoked.

## Prompt

Read the [Stack 5 index](README.md), all Stack 4 receipts, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/VOICE.md`, `docs/CONFIG.md` and current source. Inspect `src/screen_capture.rs` (Ctrl+F `fn identify_on`), `src/observation_events.rs` (Ctrl+F `pub(crate) struct ObservationInbox`), `src/inference/observation_worker.rs` (Ctrl+F `pub(crate) fn run_next`), `src/inference/consolidation.rs` (Ctrl+F `pub(crate) fn run_one`) and `src/agent.rs` (Ctrl+F `thread::sleep(Duration::from_millis(100))`). Record the exact Phase 4 commit chain and which workers are reachable in a running daemon. Inventory the configured model and installed service read-only, without loading a model, touching the owner database or restarting anything.

Write an acceptance matrix with source, fake-provider, real-provider, native X11, physical voice, installed and resource/latency tiers. Name dependencies and the allowed test fixture/target for each; specify upper bounds on duration, captures, model calls, stored bytes and cleanup before a live run. Record the current v8 schema and supported migration path. Distinguish disabled product behavior from a worker that only exists in tests. Name the Stack 4 `Settling` limitation: only a test confirmation hook exists, so production recovery after uncertain provider transport needs a qualified idle/termination signal or a safe operator recovery path. Reconcile stale roadmap wording that still calls Stack 4 merely prepared, without claiming Stack 5 work.

## Acceptance and boundary

The matrix points to P2–P10 gates, gives a repeatable baseline command set and lists every OPEN Phase 4 limit. A read-only subagent checks the baseline against the P8 receipt and source reachability. No new feature code or live capture is in P1. Write `docs/tasks/mvp5/qualification/stack-05-p01.md`; commit this documentation boundary as `MVP5 S5 P1: freeze qualification baseline`. Stop on an uncertain source revision; otherwise continue to P2.

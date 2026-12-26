# S1-P4 — private turns and new-store controls

Status: prepared, not executed. Run only after S1-P3's single-authority gate and scoped commit are accepted and direct implementation is authorized; otherwise teach one bounded private-turn exercise and wait for the learner's attempt.

## Prompt

Read `AGENTS.md`, the Stack 1 index, the [grand orchestrator](../../GRAND-ORCHESTRATOR.md), the accepted S1-P1 contract and S1-P2/P3 receipts, and current source. Inspect `src/protocol.rs` (Ctrl+F `pub(crate) enum Request`), `src/ipc.rs` (Ctrl+F `Request::Ask`), `src/inference/mod.rs` (Ctrl+F `if persistable && config.memory_enabled`) and the source-built CLI/Slint Ask entry points. Reuse the existing trusted IPC and turn coordinator.

Provide an explicit private Ask entry point through the existing client/IPC design. A private turn uses an isolated transient instance of the **same** context engine/schema, starts without normal history, and is discarded after the request. It must not enter normal prompt history, durable records, indexes, future jobs or default logs. Keep tool policy and approval checks unchanged; private mode supplies no file grant or action approval by itself. Preserve exact-turn cancellation and error reporting. Keep the initial control small and clear; full settings and privacy controls belong to later stacks.

Run a cross-mode review: persistent normal, disabled normal and private; text and finalized voice; new-store inspect/forget and restart; successful, denied/failed-action and cancelled outcomes; tool-backed history exclusions; oversized latest input; request ordering. Repair only regressions caused by Stack 1. Remove dead history code, stale comments and misleading docs once the new behavior passes its gates. Do not implement retrieval, desktop capture or background inference.

## Acceptance and boundary

Fake-provider fixtures must prove a private fact is absent from the next normal prompt, durable disk, normal in-memory engine and later restart; normal facts must be absent from private prompts. Confirm no private log payloads. Forgotten **new-store** IDs must disappear immediately and after restart, while failed deletion leaves context unchanged. Confirm no independent normal history remains, a synthetic legacy file is rejected unchanged, and no real model/device or owner database was used. Run focused tests and source verification; report live/installed acceptance as open unless separately authorized and actually observed.

Write `docs/tasks/mvp5/qualification/stack-01-p04.md` with exact results and Stack 1 handoff status. Stage only this boundary's source/tests/docs/receipt; commit accepted work as `MVP5 S1 P4: isolate private turns and verify parity`. If any Stack 1 release gate remains partial or failed, stop and do not release Stack 2.

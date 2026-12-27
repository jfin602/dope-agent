# S5-P2 — native window safety

Status: prepared, not executed. Continue under the [whole-stack authorization](ORCHESTRATOR.md); commit before P3.

## Prompt

Read P1, Stack 4 P2/P6/P8 receipts and `docs/CONTEXT.md`. Inspect `src/screen_capture.rs` (Ctrl+F `fn identify_on`, `fn capture(&self, baseline` and `foreground_window_visible`). The current synchronous X11 replies can block and allocate before the retained 4 MiB frame cap, while the childless-window rule may reject ordinary Cinnamon apps. Add a hard receive deadline and reply-size bound **before** uncontrolled allocation, using the smallest maintainable native adapter; if the library cannot enforce both, keep native background capture disabled and record the exact limit. Validate the selected top-level target with fail-closed owner/app/window identity and no full-display fallback. Do not weaken visibility, exclusion or scope checks merely to accept an ordinary app.

## Acceptance and boundary

Adversarial transport fixtures cover stalled, truncated, oversized and malformed replies; multi-child ordinary windows, changed identity, unmapped/hidden windows, excluded apps and scope mismatch. A bounded, opted-in disposable Mint/X11 target proves actual deadline/size behavior and selected-window usability before native capture is declared PASS. Without that direct proof, source may pass while native remains OPEN and P3 cannot activate a real event producer. Do not touch unrelated windows or save frames. Have a read-only subagent inspect the transport bound and identity rule. Write `docs/tasks/mvp5/qualification/stack-05-p02.md`; commit as `MVP5 S5 P2: bound native selected-window capture`. Stop on a source safety failure; otherwise continue with the recorded native gate.

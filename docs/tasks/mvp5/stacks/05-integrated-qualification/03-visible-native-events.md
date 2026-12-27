# S5-P3 — visible native events

Status: prepared, not executed. Continue under the [whole-stack authorization](ORCHESTRATOR.md); commit before P4.

## Prompt

Read P1/P2, Stack 4 P2/P3/P6 receipts and `docs/CONTEXT.md`. Inspect `src/observation_events.rs` (Ctrl+F `pub(crate) fn offer` and `pub(crate) fn capture_next`), `src/observation.rs` (Ctrl+F `pub(crate) fn change`), `src/desktop/mod.rs` (Ctrl+F `observation`) and `src/ipc.rs` (Ctrl+F `request_stream_with_status`). Add one fail-closed native event source for meaningful changes in the currently granted selected window; feed only hints into the existing bounded inbox. Do not poll the entire screen. Require general persistence, current capture plus separate storage consent, exact target, active visible same-executable client and owner-acknowledged capturing/sending status at the relevant stages. Expose a clear off/armed/working/blocked status. Never use a hidden or disconnected popup as implied permission.

Keep native subscription/capture **unavailable** if P2's transport and target gate is OPEN. A source fixture may validate event admission without activating X11. Revoke, expiry, private mode, window replacement and client loss cancel/unsubscribe and purge hints/frames. No model call or automatic derived write is added at P3; P4 connects worker scheduling. Preserve on-demand foreground screen questions.

## Acceptance and boundary

Fixtures cover off/restart-off zero subscription, burst coalescing, same-scope status ACK, hidden/disconnected client, stale epoch, window switch, private turn, revoke during event/capture and shutdown cleanup. If native P2 PASS exists, repeat a bounded opted-in selected-window event test and record actual events and exclusions without pixels. A read-only subagent reviews the no-hidden-capture path. Write `docs/tasks/mvp5/qualification/stack-05-p03.md`; commit as `MVP5 S5 P3: connect visible scoped events`. Stop on silent or unscoped capture; otherwise continue to P4.

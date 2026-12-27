# S4-P2 — permissioned event admission

Status: prepared, not executed. Continue from accepted P1 under the [whole-stack authorization](ORCHESTRATOR.md); commit before P3.

## Prompt

Read the Stack 4 index/orchestrator, P1 receipt, Stack 3 P2/P3/P5 receipts, `docs/CONTEXT.md` and source. Inspect `src/observation.rs` (Ctrl+F `pub(crate) fn capture_for_turn`), `src/screen_capture.rs` (Ctrl+F `fn capture(&self, baseline`), `src/ipc.rs` (Ctrl+F `request_stream_with_status`) and the Slint status path. Add an event-driven intake for meaningful changes in the **currently granted selected window**. Events are hints, never authority: recheck live scope, epoch, exclusion, freshness, target identity and mapped owner-visible status before capture. Coalesce duplicates and obsolete events; cap cadence, queue length, frame count/bytes/age and retries. No periodic screen sweep, key logging, clipboard reading, full-display fallback or model call in P2.

P2 wires admission and fake-source capture only; it does not activate native/background capture or a live event subscription before separate storage consent, owner controls and the P6 worker gate pass. Keep background capture off when the popup is hidden or a capturing status cannot be acknowledged by an active client. A CLI grant alone is insufficient. The Stack 3 X11 source can block on replies and allocate a malformed reply before its retained-frame cap; harden and qualify its transport receive deadline/size before enabling native background capture, or keep that native path explicitly unavailable. A childless-window rule may reject ordinary Cinnamon apps; do not widen it without a separate fail-closed identity test. A fake event/capture source may exercise the pipeline while native remains OPEN.

## Acceptance and boundary

Fixtures cover zero work off, paused, revoked, expired, private, hidden, disconnected, excluded or wrong-scope; burst coalescing, target replacement, duplicate pixels, slow capture, revoke during capture, stale queue invalidation and interactive arrival. The queue stays bounded and frames are purged. Show armed/capturing/armed-or-idle status transitions and owner acknowledgement; reserve the sending-image stage for P6. No image crosses IPC. Measure fixture CPU/RAM/queue behavior. Do not touch a live display for this source gate.

Write `docs/tasks/mvp5/qualification/stack-04-p02.md`, including the native X11 transport decision. Commit only this boundary as `MVP5 S4 P2: admit bounded observation events`. Stop on hidden or unscoped capture; otherwise continue to P3.

# Stack 4 P2 — permissioned event admission

Status: **source/fixture PASS; native event, native background capture, live desktop and installed gates OPEN**, 2026-12-26. Base revision: `0cecdca` (Stack 4 P1). Branch: `codex/mvp5-stack4-run`. This receipt belongs to the P2 commit; its hash is recorded in the next receipt.

## Visible result and boundary

The daemon has a tested, bounded inbox for change hints about one currently granted selected window. The inbox is not connected to a native event subscription or a production worker. Each offer checks the active policy lease and epoch, exact scope, freshness, private-turn exclusion and a mapped, visible client. Before a fake-source capture it checks the lease and exact target identity again, requires the client to acknowledge Capturing, checks visibility again, atomically admits a short observation unit behind interactive work, then rechecks freshness, visibility and permission. A successful capture returns to Armed after an owner-visible acknowledgement. A hidden, disconnected, replaced, expired or revoked target yields no accepted frame. Rebinding a different window identity under one grant is refused; replacement requires a fresh grant and epoch.

Only one hint is queued; the newest revision supersedes an older one. Rejected or consumed revisions are fenced against repeat work. Hint age is at most two seconds, capture cadence at most one per second, a captured frame at most five seconds old, and source I/O retries at most two with bounded delay. The existing frame cap is 4 MiB, with one retained policy frame at a time. The accepted frame is moved out of policy RAM for the caller to consume and drop; only a pixel digest remains for duplicate detection. P6 must revalidate the grant before image send or derived-record commit. P2 does not send an image, call a model, read keys or clipboard, sweep the display, or fall back to full-display capture.

The one-second capture-unit check measures elapsed time **after** the synchronous source returns. It cannot interrupt a blocked native X11 reply or bound allocation of a malformed reply. Therefore native background capture remains unavailable. P6 must either qualify a hard X11 receive deadline and reply-size bound or preserve this unavailable state. The selected-window childless rule also remains unchanged; ordinary Cinnamon applications may be rejected until separately tested under a fail-closed identity rule.

## Checks and evidence level

- `cargo test observation_events --quiet` — seven fixture tests passed before the final identity-rebind hardening.
- `make verify` — formatting, all-target compile, strict Clippy and all source tests passed before the final identity-rebind hardening: 220 passed, 0 failed, 5 intentionally ignored.
- Final `make verify` after identity-rebind hardening — formatting, all-target compile, strict Clippy and all source tests passed: 221 passed, 0 failed, 5 intentionally ignored.
- `git diff --check` — final whitespace gate passed before commit.

Fixtures cover zero work while off, paused, revoked, expired, private, hidden, disconnected, excluded or wrong-scope; burst coalescing, revision replacement, duplicate pixels, slow source, revoke during capture, stale queue, interactive arrival during status acknowledgement, stage acknowledgement and frame cleanup. A separate policy test refuses changed target identity under the same grant. Read-only review found an interactive admission race, retained pixels after lost visibility, and repeat identity/status I/O for rejected revisions. These were repaired; the final review found no P2 source blocker and called out the native transport limitation above.

The measured burst fixture offered 1,000 hints and captured two 2×2 frames in 1.338873 ms wall time and 1.332 ms process CPU. Queue peak was one hint, frame size 16 bytes, policy retained zero bytes afterward, and process peak RSS was 108,776 KiB. RSS includes the entire test process and is not attributable to the inbox alone. These are fixture measurements, not live desktop performance claims. No owner database, live display, microphone, model provider, installed service, deployment or network push was used.

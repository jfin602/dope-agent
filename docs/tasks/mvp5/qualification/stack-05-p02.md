# Stack 5 P2 — native selected-window transport boundary

Status: **source transport PASS; native Mint/X11 usability OPEN**, 2026-12-27. Base revision: P1 `c049e80`; branch `codex/mvp5-stack5-run`. This receipt belongs to the P2 commit; P3 records its hash.

## Change and limit

The native X11 source now uses one short-lived local Unix-socket connection with a five-second receive deadline and a packet gate in front of x11rb's allocator. It checks the eight-byte setup header before x11rb reserves its body (64 KiB maximum), then holds each 32-byte reply/event header until its declared total length is verified (4 MiB plus 32 bytes maximum). Body reads cannot cross the checked packet boundary, and a connection accepts at most twice the packet cap in total bytes. A remote X server has no local socket and is refused. `foreground_window_visible`, identity reads and on-demand image capture use the same bounded connection; raw frames still stay within the existing 4 MiB RAM cap and do not enter IPC or SQLite. The deadline starts after local socket connection and Xauthority lookup, so it is a reply deadline, not an entire-operation timeout.

Target identity remains fail-closed: one selected non-root top-level window with root/parent, mapped state, supported visual/depth and size, class, PID and exclusions checked at bind and again before/after image retrieval. Capture has no full-display fallback. The existing childless-window rule is unchanged. It may reject ordinary multi-child Cinnamon applications; relaxing it without proving child ownership could expose another application's pixels. No native target was named in this invocation, so ordinary-window usability and an adversarial real-X-server deadline measurement remain **OPEN**. Consequently P3 may validate hint admission in fixtures but must not enable a native background event/capture producer.

## Checks and evidence tier

Local socket fixtures cover oversized setup and packet declarations before x11rb allocation, stalled receive, truncated packet body and a complete malformed image packet. Existing observation-policy and inbox fixtures cover grant identity changes, hidden/expired/excluded or wrong-scope targets, private mode and revoked capture. These are source fixtures, not an opted-in Mint/X11 window. Focused `cargo test screen_capture --locked` passed five tests before the final complete-malformed-packet update. Independent read-only review found no confirmed transport/privacy blocker; it identified the childless-window and no-live-target limits, the reply-only deadline scope and the need for a complete malformed packet fixture, which was added. No live X11 capture, model request, microphone, owner service or owner database was used.

Verification: `make verify` passed formatting, all-target compile, strict Clippy and **272 passed, 0 failed, 5 ignored** tests after the final fixture change. `git diff --check` and scoped staged diff passed before commit. This establishes a source bound; it does not turn the native target gate into PASS.

Next dependency: P3 must preserve native subscription as unavailable while P2 native usability is OPEN; P4 may independently connect text-only consolidation under its persistence/idle policy.

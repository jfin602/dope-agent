# Stack 3 P3 — transient X11 capture

Status: **source/fixture PASS**, 2026-12-26. Base revision: `0b06dc3` (P2). Branch: `codex/mvp5-stack3-run`.

## Visible result and authority

An approved window grant now binds the selected X11 window's root, parent, class/instance, PID, geometry, depth and visual in daemon memory before status reports capture support. The on-demand adapter rejects non-X11 sessions, root/display capture, hidden or oversized windows, missing identity fields, child-bearing or reparented windows, and an excluded class/instance. It checks the same identity immediately before and after `GetImage`. The deliberately narrow top-level/childless rule can reject ordinary Cinnamon application windows; native usability has not been observed.

The policy admits capture only for one active, exact-scope, nonprivate request. It releases its mutex during source I/O, records Capturing, keeps at most one frame (1024×768, 4 MiB retained-frame cap, five-second admission age), and clears it on pause, revoke, new grant, expiry or failed capture. Duplicate pixels reuse the existing slot only within the same epoch. The adapter records capture start time and rejects a result taking over five seconds; it never stamps slow pixels fresh. Image bytes do not enter IPC, SQLite or logs. P4/P5 will attach and consume frames only after provider capability and a foreground owner-visible request are in place.

The read-only P3 review found no unscoped path or retained frame after revoke. It identified same-ID reuse with identical X11 metadata, malformed transport reply allocation, a blocking X11 reply, and limited native fixtures. We added grant-bound class instance, raw-reply length validation before image parsing, start-time freshness checks, and concurrent revoke coverage. X11 metadata is mutable and cannot prove secret-free content or distinguish a replacement that reproduces every checked field. The x11rb transport can allocate a malformed reply before our 4 MiB retained-frame check; its blocking reply has no socket deadline. These remain native adapter limits, not claims of protected-screen detection.

## Checks and evidence level

With RAM-backed Cargo output (`CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target`, `TMPDIR=/dev/shm/dope-agent-stack3-tmp`, two jobs, incremental off, debug info off):

- `cargo test observation:: --quiet` — 6 focused tests passed.
- `cargo test fixture_capture_cost_and_slot_capacity -- --nocapture` — 1,000 synthetic 2×2 captures took 1.774165 ms on this host; one retained fixture frame was 16 bytes. This excludes X11 and model time.
- `make verify` — formatting, all-target compile, strict Clippy and tests PASS; 190 passed, 0 failed, 5 intentionally ignored device/asset tests.
- `git diff --check` — PASS.

Fixtures cover zero source calls while off, private, wrong-scope, paused or revoked; exact granted calls; excluded class; changed PID or geometry; oversized/damaged frame; duplicate; one-slot retention; age expiry; source I/O without the policy lock; and revoke before a late frame completes. The native X11 path compiled but was not connected to an owner display. No live screen, microphone, owner database, installed service or network push was accessed.

## Gate and next dependency

P3 source/fixture gate: **PASS for the bounded, conservative adapter and policy boundary**. Native X11 usability and real target identity behavior remain OPEN. P4 must establish exact local image-provider capability with synthetic inputs before P5 can attach this source to an interactive turn. A hanging or hostile X server requires a later transport-level deadline and receive bound before stronger native robustness claims.

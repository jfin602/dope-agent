# Stack 3 P5 — approved text and voice screen turns

Status: **source/fixture PASS; real-provider, native desktop, physical voice and installed gates OPEN**, 2026-12-26. Base revision: `4c47c9a` (P4). Branch: `codex/mvp5-stack3-run`. This receipt is included in the P5 commit, whose hash is reported in the final handoff rather than embedded recursively.

## Visible result and authority

The Slint popup offers an explicit **Screen next** choice for a typed question or finalized push-to-talk transcript. It requires a current approved single-window scope and a per-turn confirmation. The client sends only typed scope intent, epoch, question and its own native window ID over same-user IPC. The daemon captures internally only after the exact local model passes the P4 synthetic image proof. An unavailable grant or unverified model returns an explicit screen-not-examined text result. A private or file-selected turn cannot select screen intent.

The daemon accepts this request only from the same running executable with an active, mapped, on-screen X11 window bound to the IPC peer PID. It sends **Capturing** and **Sending image** stages and waits for the client to acknowledge applying each status to its visible window; hidden, disconnected or nonacknowledging clients stop before the corresponding operation. Closing the popup requests exact-turn cancellation for text as well as voice. These checks narrow accidental hidden capture. X11 properties and the display server are owner-controlled; source fixtures do not prove that a status was rendered or unobscured, or that an installed Cinnamon window behaves as expected.

One ordered inference turn obtains a fresh frame, encodes one bounded PNG, builds the ordinary bounded context snapshot, and performs an identity, cancellation, freshness and grant/epoch check at transport admission immediately before `client.execute`. The image stays inside daemon RAM and in one user-role provider message. The model's answer is buffered until the post-response epoch check and is never written to SQLite. The screen question, visual answer, failure and text-only fallback are transient even with persistence enabled; the same behavior serves typed and finalized voice input. Revocation before send admission blocks the POST; revocation after admission invalidates the pending answer. The check and the first network byte are not atomic: a just-admitted request may still start transmission after revoke, and transmitted bytes cannot be recalled. No policy or database lock spans HTTP I/O.

## Checks and evidence level

With RAM-backed Cargo output (`CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target`, `TMPDIR=/dev/shm/dope-agent-stack3-tmp`, two jobs, incremental off, debug info off):

- `cargo test inference::tests:: --quiet` — 59 focused inference tests passed, including P5 fixtures.
- `make verify` — formatting, all-target compile, strict Clippy and all source tests PASS; 204 passed, 0 failed, 5 intentionally ignored device/asset tests.
- `git diff --check` — PASS.

Fake-provider and isolated IPC fixtures establish exact text/image body and one fresh frame, bounded request bytes, identical text/voice inference entry, persistent database reopen with no grounded exchange, ordinary exchange retention, missing/wrong grant fallback, unverified model fallback with zero capture, failed foreground callback before capture, stage ACK required before progress, revocation before send with no image POST, revocation after POST with no answer or memory write, cancellation during the sending stage with no POST, frame aging during the stage wait with no POST, and malformed provider recovery to Armed. The read-only P5 review found four source gaps in foreground admission, close cancellation, pre-send ordering and age during stage wait; these were repaired. Its final review found no remaining source authority/privacy blocker and required the post-admission race and native limits above to remain explicit.

The owner configuration still names `gemma-4-26b-a4b-qat` at `http://127.0.0.1:1234/v1/chat/completions`. P4's bounded read-only model-list query did not show that exact ID, so no synthetic image POST to that provider and no live-screen capture followed. Fake HTTP proves request behavior only. No owner database, live display, microphone, installed service, deployment or network push was used.

## Whole-stack source result and handoff

| Boundary | Commit | Source result |
| --- | --- | --- |
| P1 permission state | `8428699` | PASS; [receipt](stack-03-p01.md) |
| P2 owner controls and status | `0b06dc3` | PASS; [receipt](stack-03-p02.md) |
| P3 scoped X11 capture | `d88505d` | PASS; [receipt](stack-03-p03.md) |
| P4 bounded local image request | `4c47c9a` | PASS; [receipt](stack-03-p04.md) |
| P5 grounded text and voice Ask | this commit | PASS; this receipt |

Stack 3 is **source-qualified**. Stack 4 may consume the exact scope/epoch, transient image, cancellation and post-response invalidation contracts, but this receipt does not authorize Stack 4 execution. Native X11 visibility/usability, real configured provider image capability, physical voice parity, installed service behavior and latency/resource acceptance remain OPEN. The P3 X11 reply blocking/allocation limits and the narrow childless-window rule also remain unqualified native limits.

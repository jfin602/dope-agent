# Stack 3 P2 — owner controls and status

Status: **source and isolated IPC PASS**, 2026-12-26. Base revision: `8428699` (P1). Branch: `codex/mvp5-stack3-run`. This receipt is included in the P2 commit.

## Visible result and authority

The CLI now offers `observe status`, `grant-window <id> <seconds> [excluded-app ...]`, `pause`, `resume` and `revoke`. Grant displays exact window ID, duration and exclusion IDs and requires an interactive `yes` before the daemon changes permission. Other changes use the live IPC path and never save config or restart a service. A mutation uses one status epoch; a concurrent change is rejected rather than silently retried.

The Slint Settings pane shows daemon-reported scope, exclusions, expiry, capture capability and interpretation-storage state. Its window grant has a separate confirmation step. The main window has a persistent permission indicator with distinct off, armed, capturing, sending image, paused, expired and unavailable labels. A bounded status poll reads permission only, never screen data; a new client loads daemon status. Stale or unavailable status disables the grant button, and mutation errors are kept visible while current status refreshes. Capturing/sending are reserved states to be driven by P3/P5; no capture exists yet. Display-wide scope is rejected as unsupported and the status reports capture support false until the native adapter is implemented.

The bounded read-only P2 subagent review identified incomplete grant summaries, stale client state and settings-save restarts as the main risks. The UI reads daemon IPC status rather than config; observation changes bypass the settings-save/restart path. P5 must admit capture only through a foreground desktop client that can show capturing and sending status. A CLI grant alone is not an owner-visible capture session.

## Checks and evidence level

Commands run in the isolated worktree with RAM-backed Cargo output (`CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target`, `TMPDIR=/dev/shm/dope-agent-stack3-tmp`, two jobs, incremental off, debug info off):

- `cargo test observation --quiet` — final focused run: 4 passed, 0 failed.
- `make verify` — format, all-target check, strict Clippy and all-target tests PASS; 185 passed, 0 failed, 5 intentionally ignored asset/device tests. The final test-only disabled-capture counter assertion was followed by focused tests, not a second full suite.
- `git diff --check` — PASS.

Fixtures use disposable policy state and an isolated same-user Unix socket. They verify default-off status, grant summary fields, confirmation, exact scope/exclusions, stale replay, pause/revoke, excessive exclusion count, restart-off status and a wrong expected peer UID. The policy-level fake admission counter remains zero while off, paused, wrong-scope or revoked. The Slint source compiled with all six labels, controls and the always-visible header indicator; no native Mint interaction was observed. No real screen, model, microphone, owner database, installed service or network push was used.

## Gate and next dependency

P2 source/IPC gate: **PASS**. P3 must validate a real X11 target and use a fake capture adapter to prove zero calls while disabled, frame bounds, revoke purge and live capturing status transitions. Native desktop interaction remains OPEN.

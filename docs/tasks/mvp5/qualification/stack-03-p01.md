# Stack 3 P1 — daemon observation permission

Status: **source and isolated IPC PASS**, 2026-12-26. Base revision: `1e170ab` (contains accepted Stack 2 `a39a8d4`). Branch: `codex/mvp5-stack3-run`. This receipt is included in the P1 commit.

## Visible result and authority

Observation starts off on every daemon construction. A same-user IPC client can request effective status and submit a revision-checked grant, pause, explicit resume or revoke. Grant requires the existing one-use, same-socket confirmation. Scope and app exclusions are bounded, grants expire within 900 seconds, and every effective transition advances a per-process unpredictable epoch. A stale turn lease or replayed intent fails after pause, revoke, expiry, scope or exclusion change, including after restart. Interpretation storage remains separately off and has no write path. No screen capture or image request exists in P1.

The bounded read-only P1 subagent review identified stale/client-owned consent and concurrent worker races as the central risks. Policy is shared by daemon workers and protected by a short mutex. No policy lock spans approval. The existing socket permission and SO_PEERCRED check still gate admission; its comparison was extracted for a wrong-UID fixture. A display-wide grant rejects app exclusions, because per-app exclusion cannot be enforced there. An approved scope is not proof that a live target exists or that secrets can be detected.

## Checks and evidence level

Commands run in the isolated worktree with RAM-backed Cargo output (`CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target`, `TMPDIR=/dev/shm/dope-agent-stack3-tmp`, two jobs, incremental off, debug info off):

- `cargo test observation --quiet` — 3 passed, 0 failed; the final focused run followed the last test edit.
- `make verify` — format, all-target check, strict Clippy and all-target tests PASS; 183 passed, 0 failed, 5 intentionally ignored asset/device tests. The final test-only scope-change assertion was followed by focused tests, not a second full suite.
- `git diff --check` — PASS.

Fixtures use a disposable policy and isolated Unix socket. They cover default off, denied unconfirmed grant, confirmed scope/exclusion status, stale grant replay, pause/revoke, wrong expected peer UID, invalid scope/exclusions, expiry and stale lease rejection. The wrong-user fixture exercises the actual credential comparison with a mismatched expected UID; it does not launch a second OS user. No capture adapter exists yet, so zero disabled capture calls and native X11 behavior remain P3 gates. No owner database, live screen, model, microphone, installed service or network push was used.

## Gate and next dependency

P1 source/IPC gate: **PASS** for permission-state construction and transitions. P2 must expose readable CLI and Slint controls; P3 must connect leases and status phases to a fake and native capture adapter, prove zero disabled capture calls, and purge frames on revoke.

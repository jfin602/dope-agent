# Mentor 08 — separate terminal permission and IPC sandbox qualification

Date: 2026-12-28. Branch: `codex/mentor-integration`. Parent: `0a3457d`. Result: **PASS for source and this host's real OS sandbox through the IPC/tool path; OPEN for native desktop, live model and installed service**.

## Implemented boundary

The selected project receives no terminal capability from its read grant. A separate Terminal Diagnostics grant exists only in daemon RAM, is pinned to the confirmed root, brain and epoch, and is visible through typed IPC, `dope-agent project terminal status|enable|revoke`, and the Projects page. Enable requires one-use owner confirmation and a real sandbox preflight; grant creation advances the epoch. Revoke advances the epoch immediately, even while an Ask lease is held. Selection changes and restart drop the grant. The daemon rejects stale brain/epoch proposals after approval and before reply delivery.

The project-only model tool accepts only five fixed executable/argv profiles: Git status/diff, Cargo version/check/test with locked offline arguments. A model cannot specify a shell, cwd, extra argument or arbitrary executable. One diagnostic is allowed per turn. Each command gets a separate exact-action approval showing project/root, full argv and read-only/offline effects. A bounded per-job bubblewrap/cgroup runner repeats root, mount, namespace and process-limit checks before spawn. Revocation or Stop cancels its job; the runner reaps descendants. Output is limited to 3072 bytes and remains transient with the tool-backed answer. A nonzero test exit is reported as an executed result, not an approval failure.

## Executed evidence

- `CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify`: rustfmt, all-target check, strict Clippy and **348 passed / 8 ignored**. No failing tests.
- Focused IPC tests: separate opt-in, denied enable, stale epoch, revoke, General and unopted-project tool invisibility, an unauthorized proposal, normal Ask recovery, switch-to-B while A approval is pending, revoke during exact approval, and revoke after a real sandbox child started.
- A mock model proposed `cargo test --locked --offline` through a selected-project `ScopedAsk`. The real IPC approval and runner executed a disposable hostile Cargo fixture. Its test proved an outside sentinel, unrelated brain fixture file and inherited test secret were inaccessible; source writes and TCP connections failed. The tool result returned through the model round trip, and no raw output or answer entered the project database.
- Existing Task 07 local OS fixtures separately cover Git/Cargo positive runs, nested mounts, network, outside paths, timeout/output caps, fork pressure and detached descendant cleanup. The Task 08 IPC execution test cancels a long Cargo job after the bwrap child starts and returns before its ten-second test could finish. `/usr/bin/bwrap --version` reported `0.9.0`; Cargo/rustc reported `1.100.1`. No `dope-mentor-*` groups remained under the delegated cgroup parent after the full gate.
- Existing IPC approval tests cover denial, random ID mismatch, expiry and disconnect. No approval ID or model output grants a capability without the daemon's current scope checks.

## Limits and next boundary

This evidence uses temporary project roots, a temporary agent home and a local mock model, never the owner's source or databases. The Projects control compiled but was not exercised in a native X11 window. A live reasoning model, physical voice, installed daemon, other hosts and production performance remain OPEN. The sandbox status label means it was checked on enable and will be checked again per job; it is not a promise that the host cannot change afterward. The compact durable verified-diagnostic record described by Task 09 is still OPEN; diagnostic stdout/stderr stay transient. Task 10 must qualify the full General/A/B experience and preserve these evidence tiers.

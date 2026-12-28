# Task 07 — isolated diagnostic runner receipt (2026-12-28)

**PARTIAL, safely disabled.** Base `b521393e152473e3f4d2213f325129618d831257`; branch `codex/mentor-sandbox` in an isolated worktree. This receipt records source and local OS fixture evidence, not an installed service or a model-facing terminal feature. Task 08 must not activate this runner yet.

## Scope and host

- `src/tools/terminal_sandbox.rs`: typed internal Git/Cargo diagnostics, canonical pinned read-only root, pinned Rust sysroot, private `/home`, `/tmp` and `/build`, no network namespace, seccomp socket/connect/x32/io_uring denial, bounded output/deadline, cancellation and PID-namespace descendant cleanup. No shell string, IPC route, permission, model schema or UI activation.
- `src/tools/mod.rs`: internal registration only. `docs/MENTOR.md` and `docs/TOOLS.md` state the observed disabled status. The integration note freezes future ownership and names; it does not implement a brain.
- Qualification host: Linux Mint 22.3, kernel `7.3.0-10-generic`, `/usr/bin/bwrap` `bubblewrap 0.9.0`, x86_64. The runner fails closed on another bwrap version, unavailable required namespaces, missing toolchain or non-x86_64 seccomp profile.

## Executed checks

| Tier | Result | Evidence |
| --- | --- | --- |
| Source | PASS | `CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify`: format, all-target check, Clippy with warnings denied, 180 passed / 5 ignored / 0 failed tests. |
| Local OS fixtures | PASS for listed cases | `CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target cargo test --locked terminal_sandbox -- --nocapture`: 6 passed / 0 failed. Real bubblewrap ran fixture `git status`, `git diff`, `cargo --version`, and offline locked `cargo check` against a disposable Rust repository. |
| Local OS negatives | PASS for listed cases | Disposable outside credential and absolute/symlink path invisible; read-only workspace and outside writes denied; inherited secret FD and environment absent; TCP and mounted Unix sockets denied; x32 socket syscall returns `EPERM`; output cap, timeout and cancel enforced; double-fork/`setsid` descendants absent after parent exit, cancel and timeout; missing bwrap, root relink and unsupported namespace rejected; preflight cancellation stops promptly. |
| Native desktop, voice, model, installed service | OPEN / not applicable to Task 07 | No user-facing activation, service restart, live model, physical device or real agent store was used. |

## Remaining qualification before Task 08

- The process limit is `RLIMIT_NPROC` relative to current host-UID task count, not a measured per-job cgroup ceiling. A fork-pressure fixture has not established the exact whole-job cap under load.
- A real nested-mount fixture and hostile Cargo build-script/test fixture have not been run. The mount table is checked before launch, but mount changes during that interval have not been independently qualified. The current host profile mounts `/usr/bin`, `/usr/lib`, `/usr/lib64`, `/usr/libexec` and the selected Rust sysroot read-only; this scope needs a final security review for any new host.
- A pipe held open after the namespace init exits returns an error after one second, but its reader thread is not synchronously joined. The host bwrap identity/version probe is deadline-bound; additional failure injection would strengthen its recovery evidence.

Independent read-only reviewers identified inherited-descriptor, mounted Unix-socket, x32, preflight cancellation and descendant-coverage gaps; the first four were fixed and rerun. The remaining limits keep the overall Task 07 status PARTIAL. The code is unreachable through current IPC/model/UI paths.

## Stack boundary

Main still has v1 `MemoryStore` and mutable `AgentContext`, without the accepted common MVP 5 ContextEngine or lossless v1 migration. Existing off-main MVP 5 worktrees were inspected but not merged. Mentor 01–06 and 08–10 are **BLOCKED** by that prerequisite and this prompt's lack of MVP 5 integration authorization; Task 08 additionally requires Task 07's remaining sandbox qualification. No real database, device, model, installed service, deployment or push was used.

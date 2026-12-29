# Mentor 07 — integrated sandbox qualification

Date: 2026-12-28. Branch: `codex/mentor-integration`. Result: **PASS for the isolated runner on this host**. Terminal Diagnostics remains unreachable from IPC, model tools and UI until Task 08.

## Boundary

The qualified host reports Linux kernel `7.3.0-10-generic`, `/usr/bin/bwrap` `bubblewrap 0.9.0`, and a user-delegated cgroup v2 parent with `pids` and `memory` controllers. The runner fails closed if these prerequisites, the pinned root, required namespaces, exact Rust sysroot/linker or sandbox preflight are unavailable. A child joins its own disposable cgroup **before exec**; the group limits the whole job to 32 tasks and 1 GiB of memory with swap disabled. Namespace/process cleanup kills and removes the group. A fixed isolated Python mount guard checks `/proc/self/mountinfo` inside bubblewrap immediately before the typed diagnostic program starts, closing the interval after the host mount-table check. No model or user content is passed as a shell program.

## Executed evidence

`CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify` completed formatting, all-target check, strict Clippy and **342 passing tests with 8 ignored**. `cargo test terminal_sandbox -- --nocapture` passed 8 sandbox tests. Real fixture runs covered Git status/diff, Cargo version/check/test with offline locked arguments, a hostile build script and test, and a bounded fork-pressure program that hit the job cgroup limit. Synthetic outside credentials and symlink escapes stayed invisible; workspace/outside writes, TCP and mounted Unix sockets, a nested mount, and attempted in-sandbox mounting were denied. Output, timeout, cancellation and detached-descendant tests passed. A disposable cgroup creation/move/removal probe succeeded, and no `dope-mentor-*` cgroups remained after the full gate.

The nested-mount fixture ran in a private user/mount namespace: the host precheck rejected it, and the in-sandbox guard returned 125 before the requested program. A first hostile Cargo run exposed the sandbox's broken `cc` symlink through the omitted `/etc/alternatives`; the runner now selects the verified direct `/usr/bin/x86_64-linux-gnu-gcc-13` linker, and the fixture passed on rerun. This host-specific linker choice intentionally fails closed elsewhere.

## Limits

The result qualifies this host and these fixed profiles, not arbitrary Linux distributions, user managers, toolchains or a writable workspace. A later host must pass the same native negatives. The one-second pipe reader failure path still reports an error rather than returning a successful result; cgroup cleanup kills descendant pipe writers before a normal result is returned. Native desktop, voice, live model, installed service and actual project roots were not exercised here. Task 08 must independently verify approval, scope, cancellation and the real IPC/tool path before enabling the feature.

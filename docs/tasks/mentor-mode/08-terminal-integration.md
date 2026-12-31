# 08 — Separate terminal opt-in and exact diagnostic approvals

**Historical implemented boundary:** the 2026-12-30 owner decision replaces the separate enable step with diagnostics ready at confirmed selection when sandbox preflight succeeds. See [follow-up 01](project-knowledge/01-ready-diagnostics.md). Exact-command approval and the OS sandbox remain required.

## Objective and visible outcome
A selected project may explicitly enable Terminal Diagnostics, approve a proposed diagnostic command, and receive its real bounded sandbox result. A project selection alone grants no terminal access; General mode and background observation never advertise the tool.

## Read and verify
Read root [AGENTS.md](../../../AGENTS.md), [PROJECTS.md](../../PROJECTS.md), [MENTOR.md](../../MENTOR.md), [TOOLS.md](../../TOOLS.md), [VOICE.md](../../VOICE.md), [03](03-mentor-routing-and-memory.md), [05](05-workspace-read-grants.md), [06](06-mentor-teaching.md), [07](07-terminal-sandbox.md) and [stack README](README.md). Require accepted 03/05/06 and OS-level 07 negative gates. Inspect current `src/protocol.rs`, `src/ipc.rs`, `src/inference/mod.rs`, `src/inference/request.rs`, `src/tools/`, `src/desktop/mod.rs`, CLI and approval tests.

## Permission and execution lifecycle
- Add a daemon-owned, ephemeral per-project terminal capability independent of file-read/screen/write grants. The UI and CLI show active root, sandbox status and opt-in/revoke state. Restart, project switch, re-link and revoke invalidate the capability and increment scope epoch. No persistent operative grant.
- Advertise a typed diagnostic tool only for a selected project with valid read and terminal capabilities. Model proposes executable plus argv, never a shell string. Rust validates exact command policy, argument shapes, brain/root/epoch, limits and side effects before approval; initial vocabulary is safe diagnostics such as status/diff and explicitly qualified cargo checks/tests. A read-only workspace profile is default. Do not enable `sh -c`, sudo, network, git checkout or implicit source writes.
- Reuse same-UID, random one-use exact-action approval. Show executable, full argv, project/root, sandbox profile and expected effects. Recheck brain/epoch and command identity **after** approval and immediately before spawn; deny stale, mismatched, expired, disconnected or absent approval. A command requiring workspace mutation needs a separately designed and qualified write profile, outside this task.
- Run only through the accepted 07 runner. Bind result and whole sandbox job to immutable turn/brain/epoch; cap output/time; cancel/reap all descendants on stop/switch/revoke; never inject raw stdout into durable memory or rerun an uncertain command. Fail closed when sandbox is absent. Existing normal tools and exact file/write grants remain unchanged.

## Tests and acceptance
Test General/no opt-in invisibility, selection alone denial, valid approved diagnostic, denial/expiry/ID mismatch/disconnect, revoke during approval and execution, switch to B while A command pending, stale stream/tool proposal, invalid argv/shell injection, command bounds, missing sandbox, process-tree cancellation and normal Ask recovery. Re-run the native 07 outside-sentinel, host-secret, network and write negatives through the actual IPC/tool path. Record source, native, live model and installed evidence separately; native sandbox negative failure stops progression.

## Ownership, documentation and commit
One integration writer owns protocol/IPC/inference/tool dispatch and focused desktop/CLI controls after 06/07. No simultaneous schema or selection edits. Explain approval and cancellation state transitions in comments. Update [TOOLS.md](../../TOOLS.md), [MENTOR.md](../../MENTOR.md), [PROJECTS.md](../../PROJECTS.md), [ARCHITECTURE.md](../../ARCHITECTURE.md) and README with actual behavior. Commit as `mentor 08: add opt-in sandboxed diagnostics` with security receipt.

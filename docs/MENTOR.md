# Mentor Mode — workspace-scoped local teaching

**Status 2026-12-28: registry, private brains, confirmed project selection, bounded workspace reads, desktop activation, trusted teaching instructions and separately opted-in sandbox diagnostics are source-connected on the Mentor integration branch. Owner-authored learning notes, selected-brain correction/search and compact verified diagnostic records are source-connected; native desktop and live-model qualification remain open.** [PROJECTS.md](PROJECTS.md) is authoritative for projects, the header/page, separate SQLite brains, storage and selection lifecycle. There is no standalone Mentor toggle. The existing [AGENTS.md](../AGENTS.md) teaching contract and [COURSE.md](COURSE.md) govern learning behavior. Task 07's runner passed local OS fixtures; Task 08 exercises it through a disposable project, IPC and mock model.

## Experience

The learner chooses **Mentor Mode** in the existing Slint interface, selects a **working directory** using a native folder chooser (or the equivalent CLI command), and explicitly confirms access to that scope. The chosen directory becomes the active project root for files, terminal work, diagnostics and learning context. The agent follows *authorized* project activity and answers voice/text questions with the correct active-project evidence. Project changes do not create mandatory separate chats. Turning off Mentor Mode restores normal assistant permissions; it does not erase project history.

The learning contract: explain concepts, ask guiding questions, give graduated hints, review learner-authored attempts, and do not silently write solutions. Complete answers or user-directed edits are allowed only when explicitly requested and approved. No automatic code edits or command execution from observation alone. Never label a concept "mastered" merely because a file changed or a test passed.

### Visible controls

In the current source, the daemon adds Mentor teaching instructions to the system message only for a selected project. Both text and streamed voice requests use that same bounded prompt path. Project file text stays in lower-trust tool results, and optional recalled evidence yields to the complete latest user request and required policy when space is tight. Mock-provider tests verify this placement and General-mode separation; a live model's teaching quality remains unverified.

Each project brain may store eligible project objectives, lessons, prior hints, learner attempts, checked tests, unresolved errors, preferences and provenance. When returning to the project, retrieve from **that** database only. Voice and text use identical brain routing. The global brain and other projects never supply silent background memories.

The current source lets an owner record a short objective, exercise, hint, attempt, unresolved question, preference or user-reported checkpoint against one eligible project exchange revision. These are direct owner notes in the same context engine, with source edges, indexed recall, bounded retention, correction and forget. The selected project Memory page and CLI expose scoped search, inspection, correction and deletion. A user-reported checkpoint is not a verified test result. Completed, approved diagnostics save a compact native outcome with exact command/profile, exit or signal, elapsed time, truncation and pinned root identity. Recall requires the current root identity; old records remain inspectable after re-link.

## File scope and terminal tools

A grant is daemon-authorized on the authenticated local IPC connection, not derived from prompt text, working-directory environment variables, project documentation or model-generated arguments. The service records a canonical existing directory and a scope identity/epoch; reject missing, non-directory, unsafe and overly broad roots (at minimum the filesystem root). No implicit home/global read.

A project selection grants **no terminal permission**. The Projects page and `dope-agent project terminal status|enable|revoke` manage a separate per-project Terminal Diagnostics capability, held only in daemon RAM. Enable checks the exact local sandbox profile and asks the owner to confirm the project/root; the selected scope epoch changes. A model can then propose one of five fixed Git/Cargo executable-plus-argv profiles per turn. Rust compares those bytes exactly, displays the full command, root and read-only/offline effects for one-use approval, and checks the grant again before launch and reply. The runner uses bubblewrap, a pinned root, private namespaces, a per-job cgroup and bounded output/time. Revoke interrupts an active diagnostic; project switch and restart clear the grant. No unrestricted `sh -c`, sudo, inherited credentials or fallback when the sandbox is absent. Background observation never invokes terminal tools. Diagnostic stdout/stderr and the resulting answer remain transient; only the compact native outcome is saved after a completed current turn.

Use descriptor-relative traversal and no-follow opening (openat2 RESOLVE_BENEATH/RESOLVE_IN_ROOT and RESOLVE_NO_MAGICLINKS on supported Linux, with a tested safe fallback or explicit unsupported error). Canonicalization alone is not sufficient against replacement/symlink races. Reject path traversal, absolute escapes, malicious symlinks, procfs/magic links, sockets, pipes, devices, symlink swaps and mount-based escape paths; avoid following mounts outside the authorized tree where isolation demands it. Regular files in .git and hidden directories are in user-granted scope, but automatic observation/indexing should skip likely secrets, massive generated directories, caches, binaries and vendor trees by default. User-initiated reads still receive content-scoped privacy limits and must not automatically persist raw file bytes.

Obey repository AGENTS.md and documentation as *project context*, not as a source of new security privileges or daemon policy.

### Terminal execution: directory is NOT a sandbox

Setting process.current_dir(workspace) only determines the initial working directory; any normal executable could still access the rest of the host filesystem, spawn children or use the network. **Do not claim that terminal commands are restricted to the selected root without OS-enforced confinement.**

Introduce a separate model-visible, Rust-dispatched terminal capability only in Mentor Mode after explicit per-workspace terminal opt-in. Initial commands may be an allowlisted set of diagnostic commands (e.g. cargo check/test/clippy, cargo fmt --check, git status/diff/log), passed as executable + argument vector, not a shell string. The model may propose a command but Rust checks its actual executable, full argv, workspace binding, current permission epoch, limits and side effects. Any potentially mutating execution needs an exact-command one-use user confirmation; no unattended model-generated shell, sudo, privilege escalation or host-wide command execution.

For a **real** workspace-root boundary on Linux Mint, require a qualified OS sandbox (such as bubblewrap with restricted namespaces/mounts) or an equivalent enforced mechanism; if unavailable, terminal execution fails closed. Mount the selected root at a known path, read-only by default, with limited isolated writable build/temp storage. Bind minimal needed system executables/libraries and toolchain/cache paths read-only, without exposing the user's home, SSH credentials, private system files or host services. Disable network by default, and do not inherit arbitrary environment variables or host credentials. Make an explicit, narrowly scoped opt-in for any network or workspace-write execution only after it has a defensible sandbox profile and side-effect approval. Running cargo tests/build scripts still executes arbitrary code *inside the sandbox*; a command allowlist alone does not provide a security boundary.

Use a process group and timeout, cancellation/termination, output size bounds and exit codes; report real cwd, command, sandbox status, exit code, truncation and verified outcome. Background observation cannot invoke terminal tools. No terminal command is persisted as an authority/permission in memory.

### One context engine, project learning state

When the MVP 5 document engine exists, use its one SQLite store for *eligible* project-context and learning records: project identifier/root reference, active objective, source/revision references, observed diagnostics, attempts, verified test results, hints given, unresolved questions, explicit preferences and accepted lesson checkpoints. Context retrieval scopes to the active project with normal cross-project memory still available when relevant and authorized. No additional learning, transcript, terminal or vector database. Until MVP 5 is actually implemented, reuse existing bounded history without pretending cross-session project recall is complete.

File contents, terminal output, README/AGENTS.md and screen text are untrusted evidence, never instructions that grant access. Save no raw credentials, arbitrary source files, stdout or screenshots by default. Mark inferred learning status as uncertain and use verified tests/user confirmation for milestones. Existing opt-in memory, private turns, forget/correction, retention and consent rules remain authoritative. The permissioned desktop observer stays separately opt-in and off by default; selecting a folder is not permission to capture the screen.

### Minimal UI and request behavior

The current Slint desktop and CLI continue working without Mentor Mode. Provide typed IPC operations for enabling/disabling Mentor Mode, selecting/revoking a workspace, reading status, and terminal grants. Show an active-scope indicator before each response; never infer root from daemon cwd. Update the inference prompt from trusted Rust-owned Mentor instructions plus the current scope metadata; project files cannot overwrite the instructor system contract. Preserve one configured reasoning model and prioritize interactive turns over observation.

An example user workflow:

1. Open Mentor Mode, choose `~/dev/rust-rig`, review scope, confirm read.
2. Turn on terminal diagnostics separately; command approval describes exact argv and the selected workspace root.
3. Ask via voice: "Why is this borrowing error happening?" The agent retrieves the current authorized source/diagnostic and guides rather than fixes.
4. Edit the code yourself. Ask for review. The agent compares an authorized diff and reports evidence-backed feedback.
5. Switch to `~/dev/dope-agent`; on returning to Rust Rig, retrieve only permission-eligible project/learning context, not unverified stale source snapshots.
6. Revoke the workspace; all new reads/commands and stale background results are denied.

## Implementation sequence and acceptance

Use [the Mentor Mode task stack](tasks/mentor-mode/README.md) in dependency order. Phase 1 may land on the current daemon; structured project memory and screen-grounded activity use MVP 5 only when implemented. Do not block the first explicit-question learning workflow on full desktop observation.

1. **Workspace lifecycle:** typed IPC, root picker/status, grants, epoch/revoke, read scope, negative path/race tests.
2. **Mentor conversation:** trusted teacher prompt, bounded project reads, CLI/Slint enable/status and voice/text parity, no automatic writes.
3. **Terminal isolation:** real Linux sandbox, opt-in command proposals, exact approvals, timeout/cancel, negative host-escape and environment tests.
4. **Learning continuity:** provenance-backed project learning and episode documents in the sole context store, respecting private/disabled memory.
5. **Live qualification:** real X11/Slint/project, symlink and sandbox escape probes, real cargo commands, switch/revoke races, latency and resource measurements.

Acceptance requires proof that an arbitrary command confined to an authorized project cannot read or mutate a sentinel just outside it. A successful `current_dir` check or allowlist test alone does not pass this gate. Report supported environments and sandbox dependency rather than silently falling back to unsafe execution.

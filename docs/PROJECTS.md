# Projects — selected experience and storage contract

**Owner revision 2026-12-30 — implementation in progress:** In this worktree, confirmed selection makes Terminal Diagnostics ready when the read-only/offline OS sandbox preflight succeeds; each exact command still needs one-use approval. If preflight fails, the project remains selectable and diagnostics show unavailable. The bounded documentation map and source-linked project knowledge refresh are source-implemented. Facts are unverified and cited to a complete, current document revision; owner-facing refresh controls and integrated qualification remain in progress. The [follow-up stack and orchestrator](tasks/mentor-mode/project-knowledge/README.md) define the work. The installed build still requires a second terminal enable action and does not map or ingest docs.

**Current status:** Registry, Projects page, private brains, confirmed selection, bounded workspace reads, selected-brain Memory, trusted teaching, owner-authored learning notes and separately opted-in diagnostics are in `main`. This worktree additionally implements ready diagnostics at selection in source. Native Mint/Cinnamon/X11 project flows and the owner-installed core lifecycle have prior receipts; live-model, physical-voice and complete installed diagnostic qualification remain open. This document supersedes any earlier Mentor Mode design requiring a separate mode toggle or mixing all project memories in one physical database. The existing `AGENTS.md` teaching contract remains in force. See [MENTOR.md](MENTOR.md), [MEMORY.md](MEMORY.md), [CONTEXT.md](CONTEXT.md), [CONFIG.md](CONFIG.md) and [TOOLS.md](TOOLS.md).

## Product behavior

A **Project** is a named, user-created association with a single, explicit working directory and a distinct local memory database. **Selecting a project activates Mentor Mode automatically** for text, voice and the companion. There is no additional Mentor Mode switch. With no project selected, Dope Agent is the normal general-purpose assistant, using the original general memory/context. Projects are **not chats**, and changing or hiding the window does not delete or merge memory.

The existing Slint window's **top header row** gains a **Projects** button. It opens a Projects page **inside the existing window**, not a second dialog or web UI. The page lists registered projects and offers **Create Project**, **Select**, **Back**, and **Return to General Assistant**. A creation flow asks for:
1. User-visible display name (validated, unique enough to disambiguate; renameable without changing identity).
2. One working directory: choose an existing folder, or optionally create a new folder at an explicitly chosen parent and name. No implicit filesystem creation from an inferred path.
3. Confirmation of the actual canonical folder and the resulting workspace-file read scope. State that the selected directory and its nested regular files may contain secrets, and that only bounded on-demand reads are permitted.
4. Notice that project creation produces a **separate persistent local SQLite brain**, even if general-assistant persistence is disabled. Provide explicit Create/Cancel, and show errors without registering a partial project.

On selecting a project, the header's prominent title changes from **Dope Agent** to the **project's display name** (e.g. "Rust Rig"); the subtitle can read "Mentor • Rust project" or the canonical short root. Include a visible projects-navigation affordance so the user can return to Projects. Settings, Memory, Pin and Sticky retain their own behaviors; memory inspection now targets **the selected brain**. On Return to General Assistant the title reverts to "Dope Agent". Header width/drag-area geometry needs adjustment: the existing hard-coded drag zone and controls occupy the 460px popup. No overlap, clipped title over buttons, lost drag area or click-through; test long project names and small window layouts. If a project is renamed, update header/list immediately.

The selection is daemon-owned, shared by CLI/desktop/voice clients. The source-built Slint Projects page now requests the confirmed transition and updates its title only from a daemon `BrainStatus` response. Dismissing the popup does not reset the active project. After daemon restart, registered projects remain available; start in general mode until the user explicitly reselects a project and renews workspace-file authorization (the prior filesystem grant is not silently restored). Changing project while a turn or approval is active must wait for verified settlement or cancel and fully settle before the new context becomes active. The UI must not display a newly selected project while old context is still answering.

## Storage: one context engine implementation, distinct physical brains

Use the **same versioned SQLite context-engine schema, migrations, indexing, retrieval, provenance, retention, inspection/correction/forget and privacy contract** for the general assistant and all projects. **Each brain is its own SQLite database file and own transient context**. Do not build an independent second transcript, vector or teaching-memory system.

Application-owned layout (project directories appear only after explicit registration):

```text
~/.config/dope-agent/
├── config.env
├── memory.db                         # GENERAL brain; legacy location retained
├── projects/
│   ├── <stable-project-id>/
│   │   ├── project.json              # NON-memory registry metadata: ID, name, canonical root
│   │   └── memory.db                 # ONLY this project's context and learning records
│   └── <another-stable-project-id>/
│       ├── project.json
│       └── memory.db
└── logs/                             # optional, no raw conversations by default
```

Each stable, random project ID is independent of the display name or folder basename. Never derive database paths from user-supplied names; never place the brain inside the working directory or inside Git; never rename a database when the display name changes. A project manifest/registry holds **only management metadata, not conversation records, summaries or a second memory authority**. Listing projects reads validated manifests; do not use the general assistant's `memory.db` as a cross-project index. Root relocation requires explicit user re-link with directory reauthorization; stale paths fail closed.

**Creating a project explicitly opts into that project's persistent brain.** It does not turn on global `DOPE_MEMORY_ENABLED`. If general persistence is disabled, the general assistant continues using in-memory-only context per [CONTEXT.md](CONTEXT.md). Project private turns must still use isolated transient context and never write the project's DB. Deleting/unregistering a project must distinguish **remove from list** from **delete private project brain**, with exact confirmation, path display and backup/security-deletion caveats. Never delete the source working directory during project removal.

Private ownership/permissions: application directories 0700, each project database and manifest 0600, validated ownership, directory/file identity and symlink safety. The external source root must be a user-owned directory; common group-writable workspaces such as mode 0775 are valid. Create project manifest and DB with safe recovery/rollback so failures do not produce falsely selectable entries. Do not touch an existing general store or another project's DB during creation, migration or deletion. Unknown/corrupt project schemas fail individually, never silently reset or cascade damage. Use local backups before migrations; independent files reduce accidental mixing but are not encryption or immunity to disk corruption.

### Isolation invariants

- Selecting A routes **all** completed user/assistant exchanges, working context, observation-derived eligible records, lesson progress and retrieval/index/inspection to **A only**. Selection B routes all of those to **B only**. General mode targets general only. No global→project or A→B automatic retrieval, summarization, tool-result reuse, prompt contamination or lesson mastery transfer.
- The separately enabled Screen monitor can run while A or B is selected. It starts off after every daemon start and requires a fresh checkbox action for that session. Each background capture/model/write unit holds the selected brain and epoch until it settles, supplies that project's owner-selected name and confirmed root to the observer as context data, and stores only in the selected brain. A switch invalidates the cached frame and pending hint before the next sample.
- The same speech/model services and agent daemon are reused; only context/storage identity changes. Do not spawn a local LLM or independent agent daemon per project.
- Project identity is a trusted Rust-side request/scope value, not an LLM-selected DB path. Bind each turn, command proposal, pending background job and database transaction to immutable **brain ID + scope epoch**. Reject late results from prior selections, including streaming voice replies, capture interpretations, tool approvals and writes.
- Never keep one independently mutable global five-exchange `AgentContext` that spans several brains. Until MVP 5 replaces it, either isolate an in-memory context per selected store with full tests or defer functional project activation; do not label separate DBs isolated while recent messages still leak.
- Each project's FTS index, durable metadata, evidence links and consolidation jobs remain inside its DB. Cross-project import/transfer (if offered later) is a separate, explicit user-approved export/import operation, never background recall.
- A planned logical `PROJECT.md` document lives inside each project's existing `projects/<stable-id>/memory.db`; General's separate `memory.db` holds a logical `MEMORY.md`. The names indicate Markdown presentation, with no extra files in the agent home or source root. These bounded records are revised through validated maintenance even when Screen monitor is off. The project model draws from authorized code and docs reads and keeps source revisions, uncertainty and conflicts. Check included claims against supporting-source freshness each turn; revisit important or aged claims during idle time. A project turn receives only that project's current `PROJECT.md`; a General turn receives only General's `MEMORY.md`. A document cannot grant workspace, terminal, screen or source-write permission.
- Memory inspection, forget, backups, retention and deletion apply to the **selected** store and visibly name that project. Stable IDs are unique *within a brain*, so pass project/brain identity with any ID-based IPC operation; never assume an integer record ID is globally unique.

## Workspace access and terminal

Selection is itself the explicit action to enter Mentor Mode and confirm bounded reading under the selected working directory; no extra Mentor toggle. Under the revised target, that same visible confirmation also covers availability of sandboxed diagnostics, while each exact command still requires approval. Selection does not authorize screen capture, writes outside the existing exact-destination approval policy or arbitrary native actions. The read scope is a securely validated, descriptor-relative subtree, not a prompt hint. Limit read size, per-turn counts, hidden/private content exposure, and documentation refresh. Show visible grant state and let the user revoke, pause or leave the project.

This worktree enables the RAM terminal grant during confirmed project selection only after sandbox preflight; the Projects page and CLI show grant, active root and sandbox status. Every exact Git/Cargo diagnostic keeps its own approval. The existing profile mounts the workspace read-only, isolates build output and blocks network access. Revocation is immediate even during a turn; switching projects and restarting the daemon invalidate the grant. `current_dir(root)` alone is never the boundary. No source mutation profile is implemented. See [MENTOR.md](MENTOR.md) for detail.

### Documentation map in this worktree

`dope-agent project docs` reports only metadata for the active brain and epoch: eligible relative paths, full file size, excerpt truncation, skipped/unavailable counts and partial coverage. The mapper starts at root `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `docs/README.md` and `docs/index.md` when present, then follows at most 48 local links from those routing pages to named architecture, design, setup, convention or overview documents. It reads at most 12 files, 16 KiB each and 64 KiB total, within five seconds. Paths are ASCII, at most 180 bytes, and exclude hidden, generated, vendor and credential-like components. Every open uses the selected root's `openat2` beneath/no-symlink/no-mount policy. A switch, revoke or competing interactive request stops the scan. Excerpts remain in RAM and are not sent in the map response or stored in SQLite. The daemon's lower-priority refresh uses at most four model units per confirmed selection, each against one complete excerpt. It stores no raw document body. Unchanged sources make no model call; changed sources retire dependent facts and their search entries. The selected Ask path cites only current facts with a relative source path, observation time and unverified label. This worktree has not qualified an actual loaded model or the installed service.

## End-to-end acceptance

1. Create Rust Rig with an existing working folder; assert a new private `projects/<id>/memory.db` exists and a correct manifest is registered; no DB is created in the Git repository.
2. Select Rust Rig; header shows "Rust Rig", teacher behavior is active automatically, and memory inspector shows Rust Rig records only.
3. Create/select another project with identical lesson phrases; model/context/FTS/inspection under project B do **not** reveal A's phrase, even while general assistant memory contains a third phrase.
4. Switch A → General → B → A; context resumes exactly each store with no old in-flight results, approvals or tool grants following the switch.
5. Restart daemon; project records survive but workspace grants do not silently resume. Re-select to resume. Unknown/corrupt project DB blocks only that project.
6. Test long project titles, navigation to Settings/Memory, Pin/Sticky, voice and text, create cancel/error, rename, duplicate root, missing folder, path traversal and symlink swaps.
7. Under the revised target, Terminal Diagnostics becomes ready only after confirmed project selection and successful sandbox preflight; no command executes without its exact one-use approval. Sandbox escape, network and host-secret tests fail closed. Project selection does not enable screen capture.
8. Deleting one project's brain leaves its source folder, other project brains and general `memory.db` unchanged.

Treat isolated source tests, local OS sandbox fixtures, live model, native desktop and installed/service qualification as distinct receipts. Source fixtures cover creation, private storage, naming, re-link, unregister, deletion, confirmed selection, revocation, bounded file reads and approved diagnostic execution. The [native desktop follow-up](tasks/mentor-mode/qualification/10-native-desktop-and-provider-preflight-2026-12-28.md) covers the tested project UI flows on Cinnamon/X11 with a disposable profile; the [owner-installed follow-up](tasks/mentor-mode/qualification/10-owner-installed-2026-12-28.md) covers the core installed lifecycle and one tooltip. Drag/focus edges, live voice/model answers and installed diagnostics remain unqualified.

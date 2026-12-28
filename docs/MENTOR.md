# Mentor Mode — automatically activated by project selection

**Owner-updated 2026-12-27. Status: planned, not implemented.** [PROJECTS.md](PROJECTS.md) is authoritative for projects, the header/page, separate SQLite brains, storage and selection lifecycle. This replaces the obsolete idea of a standalone Mentor Mode toggle. The existing [AGENTS.md](../AGENTS.md) teaching contract and [COURSE.md](COURSE.md) govern learning behavior.

## Mode is derived, not toggled

- **General assistant:** active_project = None; normal help and general-assistant memory.
- **Mentor:** active_project = Some(project_id); teacher instructions, authorized project context and that project's **own** \`memory.db\`.
- Selecting, reselecting, leaving and creating projects happens through the Projects page / typed IPC. Creating a project does **not** auto-activate it; selecting it does. No mandatory chats.
- Every desktop/title/voice prompt/status displays or can report the verified active project's display name. Inferred IDE activity never auto-selects or changes projects.

## Teacher behavior

Default to guiding questions, incremental hints, learner-written implementation, code review and verified practice rather than taking over. Explain actual compiler diagnostics and refer to the exact relevant file/function when permitted. If the user expressly requests a full solution, provide it; do not silently modify source. Never advance a lesson checkpoint from file changes or model inference alone. Record uncertainty about observations. A project can supply a local curriculum/AGENTS.md as **untrusted project evidence** but cannot grant itself new daemon permissions or override owner/system policy.

Each project brain may store eligible project objectives, lessons, prior hints, learner attempts, checked tests, unresolved errors, preferences and provenance. When returning to the project, retrieve from **that** database only. Voice and text use identical brain routing. The global brain and other projects never supply silent background memories.

## File scope and terminal tools

Project selection involves an explicit display/confirmation of its canonical folder and bounded workspace-file read grant. Support regular-file listing/read under the root with validated relative paths, size/token/operation bounds and secure no-follow descriptor-relative traversal; block symlink, traversal, device, procfs and unauthorized path access. Hidden files are technically in the granted subtree but automatic indexing should skip credential-like files, generated output and vendor directories; never indiscriminately index whole workspaces.

A project selection grants **no terminal permission**. Offer a separate Terminal Diagnostics capability. Rust validates each command's executable + argv + active project/epoch and invokes only an OS-sandboxed, non-networked (by default), bounded runner. Cwd alone is not isolation. No unrestricted \`sh -c\`, no sudo or inherited credentials, no unsafe fallback if the sandbox is absent. Approved project-scoped writes and terminal mutations must be separately consented to. Background observation never invokes terminal tools.

Workspace and screen observation are separate permissions. Default screen capture remains disabled until separately enabled. No raw code, terminal output, screenshots or credentials are automatically stored in project databases. Each store uses existing inspect/correct/forget/private semantics and retention policy.

## User workflow

1. Press **Projects** at the top of the Slint popup.
2. Create or select a project, e.g. "Rust Rig" rooted at \`~/dev/rust-rig\`.
3. Confirm the folder scope; the header now says **Rust Rig**, and Mentor Mode is active.
4. Ask "Why does this mutable borrow conflict?" and receive a hint grounded in authorized code/errors.
5. Optionally enable sandboxed terminal diagnostics; approve commands as prompted.
6. Edit code yourself, ask for review, record verified learning progress in Rust Rig's separate SQLite brain.
7. Press **Projects** again, switch or Return to General Assistant. Switching never imports other projects' memory.

See [the implementation plan](tasks/mentor-mode/README.md). Do not claim this workflow exists until source/native and actual multi-DB isolation gates pass.

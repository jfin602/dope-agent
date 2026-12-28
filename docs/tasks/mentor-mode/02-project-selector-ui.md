# 02 — Slint Projects management page

## Objective and visible outcome
The top header opens an in-window Projects page. Users can list, create, rename, re-link, unregister and separately request confirmed brain deletion, with clear errors and a way back. The Select control remains disabled until Tasks 03 and 05 prove isolated brains and confirmed folder reads. Creating a project does not activate Mentor Mode.

## Read and verify
Read root [AGENTS.md](../../../AGENTS.md), [PROJECTS.md](../../PROJECTS.md), [MENTOR.md](../../MENTOR.md), [ROADMAP.md](../../ROADMAP.md), [COURSE.md](../../COURSE.md), [VOICE.md](../../VOICE.md), [01 prompt](01-project-registry-and-databases.md) and its receipt, and [stack README](README.md). Inspect `ui/assistant.slint` for the 460px header, literal title and `WindowMoveArea`; inspect `src/desktop/mod.rs` and `src/desktop/settings.rs` for Settings/Memory, close-to-hide and callbacks. Verify actual IPC from 01.

## Scope and contract
- Add a Projects button and an exclusive in-window page alongside transcript, Settings and Memory. Keep Pin, Sticky, drag, voice/send, close/reopen and existing settings accessible. Do not add a second window or a decorative-only control.
- Show current project status from daemon IPC, list display name plus full canonical folder, and distinguish “registered with private DB, activation unavailable” from selectable. Create flows support existing folder or explicitly new folder at a selected parent; show the path and dedicated DB disclosure before confirmation. Cancel produces no registration.
- Wire real typed create/list/rename/re-link/unregister/inactive-restore/delete-brain operations. Keep inactive registrations discoverable for restore or exact-confirmed brain deletion. Deletion displays stable ID/name/path and stays separate from unregister; never delete the source folder. Loading, empty, invalid, stale, duplicate and failed states remain usable.
- Use responsive header spacing with an adequate drag target and reachable controls at the existing small window size. Reserve dynamic title behavior for Task 04; no optimistic project activation or Mentor toggle.
- Show Terminal Diagnostics as unavailable until the separate sandbox and opt-in gates are complete; project selection or registration never implies it.
- Scope excludes brain selection, memory routing, terminal, automatic screen capture and changing global memory settings.

## Tests and acceptance
Test page exclusivity, create/cancel/error, rename/re-link/unregister/inactive-restore/delete distinctions, repeated open/close, long names and paths, no overlap/click-through and disabled selection. Compile Slint and run focused desktop/UI tests. A real Mint/Cinnamon/X11 visual check of hit targets, drag, Pin/Sticky and folder picker is a separate native gate; mark OPEN if unavailable. Do not infer installed behavior from source compilation.

## Ownership, documentation and commit
Own `ui/assistant.slint` and a focused `src/desktop/projects.rs`; the integration owner alone edits shared `src/desktop/mod.rs`. Run in a separate worktree from MVP 5 work and freeze 01 management IPC first. Comment non-obvious page state and error transitions. Update [PROJECTS.md](../../PROJECTS.md), [ARCHITECTURE.md](../../ARCHITECTURE.md) and README only with observed source/native status. Commit as `mentor 02: add project management page`; include screenshots or native notes only if actually observed.

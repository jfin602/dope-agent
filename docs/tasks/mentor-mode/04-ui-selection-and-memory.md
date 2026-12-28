# 04 — Confirmed project selection, title and Memory UI

## Objective and visible outcome
The user selects a project from the Projects page, sees its exact display name in the header, uses existing Memory list/delete against that brain, and can Return to General Assistant. Selection automatically derives Mentor Mode. A failed or unsettled switch leaves the previous title and context visible. No separate Mentor toggle.

## Read and verify
Read root [AGENTS.md](../../../AGENTS.md), [PROJECTS.md](../../PROJECTS.md), [MENTOR.md](../../MENTOR.md), [VOICE.md](../../VOICE.md), [TOOLS.md](../../TOOLS.md), [02](02-project-selector-ui.md), [03](03-mentor-routing-and-memory.md), [05](05-workspace-read-grants.md) and [stack README](README.md). Require accepted 02, 03 and 05 receipts, including confirmed folder-scope behavior; otherwise keep Select disabled. Inspect `ui/assistant.slint`, `src/desktop/mod.rs`, `src/desktop/projects.rs`, `src/desktop/settings.rs`, `src/protocol.rs` and `src/ipc.rs` as they exist then.

## Interface, lifecycle and scope
- Use daemon-confirmed `BrainId`, display name and epoch from 03. Project selection shows canonical root and asks for explicit bounded read-scope confirmation from 05. Create remains separate from Select. After success, header title is the project display name and a compact Mentor/root subtitle; General shows “Dope Agent.” Full long name/root remain readable in Projects.
- The Projects/Settings/Memory panels are mutually exclusive; reflow the 460px header so Projects, Pin, Sticky, Settings, Memory, close and drag remain usable. Renames refresh list and header by stable ID. Multiple clients observe the same daemon selection, including after re-show. On daemon restart show General until a new selection and grant.
- Disable switch while text/voice Ask, capture, approval, stream or settlement is active. A busy/unknown status is visible; do not optimistically change title or clear an old response. Invalidate pending Memory list/delete confirmations and local async callbacks by brain/epoch when selection changes. Voice and text submit with the same confirmed identity.
- Memory inspector labels the selected brain. Existing list/delete operations carry brain-qualified IDs and clear stale rows on switch. Correction/forget controls remain for Task 09 after MVP 5 07; do not add placeholder buttons here. General Settings memory toggle must not imply project persistence follows it.
- Scope excludes registry internals, model prompt policy, terminal grants, screen capture and source edits.

## Checks and evidence
Targeted tests cover select/general, failed and busy switch, active-project re-link/unregister/delete denial, restart to General, rename, stale callbacks, two desktop clients, same integer memory ID in A/B, inspector switch, long name truncation, 460px hit targets and existing Pin/Sticky/voice controls. Compile Slint. Native Mint/Cinnamon/X11 review exercises real header/drag/Back/create/rename/select/Memory. Live voice/text parity and installed behavior need separate receipts; do not call them passed from fixture UI tests.

## Ownership, documentation and commit
The UI owner edits `ui/assistant.slint`, `src/desktop/projects.rs` and the integration-owner-approved seam in `src/desktop/mod.rs`; do not edit shared protocol concurrently with 03/05/08. Explain async state invalidation in comments. Update README, [PROJECTS.md](../../PROJECTS.md), [ARCHITECTURE.md](../../ARCHITECTURE.md) and [COURSE.md](../../COURSE.md) only for observed behavior. Commit as `mentor 04: activate projects in desktop` with focused source and native evidence.

# 01 — Terminal Diagnostics ready at project selection

## Outcome and Rust concept

After confirming a project root, the Projects page and CLI report Terminal Diagnostics **on** when the exact offline/read-only sandbox is available. No second enable action is needed. Every concrete diagnostic still needs its one-use command approval. This slice teaches atomic state transitions: prepare fallible resources before publishing a new brain/epoch, then replace old grants together.

## Read set and scope

Read [stack README](README.md), [PROJECTS.md](../../../PROJECTS.md), [MENTOR.md](../../../MENTOR.md), [TOOLS.md](../../../TOOLS.md), [03 selection](../03-mentor-routing-and-memory.md), [07 sandbox](../07-terminal-sandbox.md), [08 terminal](../08-terminal-integration.md), and current `src/projects/selection.rs` (Ctrl+F `pub(crate) fn select_project`), `src/ipc.rs` (Ctrl+F `Ok(Request::ProjectSelect`), `src/desktop/projects.rs` (Ctrl+F `apply_terminal_status`), `ui/assistant.slint` (Ctrl+F `Terminal Diagnostics`), CLI and sandbox tests. Do not replace the existing runner or broaden its command profiles.

## Implementation contract

- The one project-selection confirmation names the canonical root, bounded file reads and ready diagnostics. It explains that the sandbox is offline/read-only and each exact command will be approved separately. Selection grants no screen capture, source write or unrestricted terminal.
- Before publishing the selected brain, verify its root/DB and preflight the exact sandbox/root identity. Install the read grant and, when available, a fresh terminal grant as one confirmed epoch transition. Avoid calling the public enable path while holding the same router lock or creating an intermediate selected-with-stale-grant state.
- If sandbox preflight is unavailable, select the project with file reads and return a clear terminal-unavailable reason. Do not advertise the diagnostic tool. Keep General and all other projects functional. Re-selecting a project uses fresh preflight; daemon startup never restores a grant.
- Preserve independent revoke. A deliberate revoke disables diagnostics for the current selection until a new explicit enable or a new confirmed project selection. Switch, re-link, General and restart revoke any old grant and fence in-flight work. Keep the existing exact executable/argv allowlist, one-use approval, output/time limits, cgroup/namespace cleanup and no-shell policy.
- Update Projects page status and copy after authoritative daemon confirmation; never optimistically show on. Keep CLI `project terminal status|enable|revoke` usable, with enable serving recovery after explicit revoke or a newly available sandbox.

## Checks and boundary

Use disposable A/B roots. Assert successful selection reports on, General off, project switch revokes A and enables B only after B preflight, restart off until re-selection, revoke during approval/job, stale epoch/approval rejection, and no diagnostic advertisement when sandbox is missing. Re-run actual OS sandbox positive and outside-root/secret/network/write negatives through IPC, not just a mock. Verify that unavailable sandbox still permits project selection and displays why. A failed native sandbox or descendant-cleanup negative is FAIL.

Record source and OS fixture results separately; native desktop, live model and owner-installed results remain OPEN unless actually exercised. Update relevant docs with **implemented** status only after checks pass. Commit an accepted boundary as `project knowledge 01: ready sandbox diagnostics on selection`.

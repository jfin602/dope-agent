# S3-P2 — owner controls and status

Status: prepared, not executed. Continue from accepted P1 under the [whole-stack authorization](ORCHESTRATOR.md); commit before P3.

## Prompt

Read the Stack 3 index/orchestrator, P1 receipt, `docs/CONTEXT.md`, `docs/CONFIG.md` and source. Inspect `src/commands.rs` (Ctrl+F `memory`), `src/protocol.rs` (Ctrl+F `pub enum Request`), `src/ipc.rs` (Ctrl+F `Request::MemoryDelete`), `src/desktop/settings.rs` (Ctrl+F `Settings`) and `ui/assistant.slint` (Ctrl+F `Settings`). Expose P1's effective permission, approved scope, exclusions, freshness capability and pause/revoke status through bounded same-user CLI/IPC. Add small Slint controls for explicit scope selection, grant, pause and revoke, with a persistent visible **armed** indicator. Define separate daemon-driven **capturing** and **sending image** status for P3/P5 to wire, so a grant never claims that capture has happened. Show unsupported or stale status clearly. Closing/replacing the client cannot silently change authority.

Use typed requests with bounded fields and confirmation before enabling a selected scope. Do not send image bytes through IPC. A settings save must not restart the installed service merely to apply a runtime revoke; keep the live policy path independent of startup config. Display the interpretation-storage permission separately and off; do not provide a path to persist observations yet. Preserve independent Pin/Sticky and existing voice/memory controls. Define how each client presents capture/sending status while active; if a path cannot make that status visible to the owner, later capture on that path must fail closed. No capture or provider image request is in P2.

## Acceptance and boundary

Use isolated IPC and Slint-source fixtures to verify default-off display, exact scope shown after grant, distinct armed/capturing/sending state representation, pause/revoke reflected in CLI and UI, replaced-client status, invalid/stale request rejection, long/excessive exclusion input, replay of old grant intent, same-user boundary and zero fake capture while disabled. P3/P5 must test the live status transitions and clearing after failure/revoke. Native desktop interaction remains a separate gate; source compilation alone does not prove indicator visibility on Mint/X11. Record whether an unsupported scope is disabled rather than pretending it is enforced.

Write `docs/tasks/mvp5/qualification/stack-03-p02.md`. Commit only this boundary as `MVP5 S3 P2: expose observation controls and status`. Stop if UI/CLI state can misrepresent authority; otherwise continue to P3.

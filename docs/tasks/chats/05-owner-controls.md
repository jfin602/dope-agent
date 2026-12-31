# 05 — CLI and Slint chat controls

## Outcome and Rust concept

The owner can find and manage chats in the existing Slint window or CLI. The active brain and chat remain visible during text and voice use without forcing a list interaction for each turn. This teaches typed IPC state and UI event ownership.

## Read set and ownership

Require accepted [04](04-lifecycle-and-retention.md). Read [CHATS.md](../../CHATS.md), [ARCHITECTURE.md](../../ARCHITECTURE.md), [PROJECTS.md](../../PROJECTS.md), `src/protocol.rs` (Ctrl+F `BrainStatus` and `MemoryListScoped`), `src/commands.rs` (Ctrl+F `memory list`), `src/desktop/mod.rs` (Ctrl+F `projects::wire`), `src/desktop/projects.rs` (Ctrl+F `BrainStatus`) and `ui/assistant.slint` (Ctrl+F `Projects`). Inspect current uncommitted UI work before editing it; use an isolated worktree if necessary.

## Implementation boundary

- Add bounded same-user typed IPC and CLI for chat list/new/status/select/rename/search/archive/delete, saved-memory choice, clear context and one-request other-chat reference. Include brain, chat and expected epoch/revision on mutations; the daemon remains authoritative. Search only the selected brain, return bounded previews with stable IDs and no private or deleted content. Mutation errors must leave the UI's current selection truthful.
- Add an in-window Chats page and current-chat indicator to Slint. Display project name separately from chat title. New Chat, rename, switch, search, archive and confirmed delete are accessible without losing a composer draft, Pin/Sticky state, voice mode, Projects or Memory controls. Long titles and Mini/Extended windows remain usable. A private chat is visibly ephemeral. A switch in progress cannot display the destination chat as active until the daemon confirms settlement.
- Text and voice submissions use the same visible active chat. Hiding/reopening the window preserves it. On project return, show that project's last chat only after successful project selection and renewed scope confirmation. General persistence off shows transient chat state and no restart promise. User-driven chat management is not exposed as model tools.

## Checks and gate

Test typed IPC/CLI against disposable General/A/B stores: pagination/search, duplicate titles, invalid IDs, stale epoch/revision, delete confirmation/denial, disabled General persistence and private omission. In a source-built Slint client, check create→switch→ask→return, long title, draft preservation, chat indicator, voice/text parity, project switch, Pin/Sticky independence, hidden/reopened state and pending-turn switch. Report native display availability separately. Stop on a UI label that claims a chat switch before daemon confirmation or a control that targets the wrong brain.

Write a receipt and commit an accepted boundary as `chats 05: expose owner chat controls in CLI and Slint`.

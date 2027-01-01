# 01 — Group the visible turn

## Outcome and Rust concept

One current or retained Slint turn shows its user message and time, a keyboard-accessible Working disclosure, a divider and the answer. Current status may supply only observed, neutral progress. Verified completion collapses the disclosure to Finished with client-measured elapsed time; error, cancellation, approval waiting and uncertain settlement keep their true states. This teaches turn identity, UI state ownership and monotonic timing.

## Read set and implementation boundary

Read [CHATS.md](../../CHATS.md#live-turn-presentation--planned-not-implemented), `src/protocol.rs` (Ctrl+F `pub struct ChatTurnSummary`), `src/desktop/chats.rs` (Ctrl+F `fn read_turn`), `src/desktop/mod.rs` (Ctrl+F `window.on_submit`) and `ui/assistant.slint` (Ctrl+F `TranscriptTurnRow`). Preserve the existing brain/chat/turn lease and generation checks. Carry saved timestamps and stable IDs into visible rows; use a monotonic clock for current duration, never infer a saved turn's old duration. Keep bounded Working state in desktop RAM, reconcile asynchronous transcript reloads without erasing the current turn, and discard private details on closure. Hiding/reopening the same client preserves session details; a client restart restores completed pairs without invented work history. Do not copy provisional thought text from the current progress label into Working. Keep existing Markdown, copy, speech, Mini/Extended and scroll behavior. No new daemon activity event belongs to 01.

## Checks and gate

Use disposable fixtures for retained/current turns, reload during a response, long answer, brain/chat switch, private closure, failure, cancellation, approval and uncertain settlement. Assert only verified completion says Finished, elapsed time is measured, stale details never attach to a different turn, and retained text is unchanged. If a native Slint session is available, check disclosure keyboard access and scrolling; otherwise leave that tier OPEN. Record evidence in `qualification/01-turn-shell.md` and commit a passing boundary as `transcript 01: group live turns in Slint`.

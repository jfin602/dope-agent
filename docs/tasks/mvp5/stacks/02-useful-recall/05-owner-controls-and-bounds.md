# S2-P5 — owner controls and bounds

Status: prepared, not executed. Continue automatically from accepted S2-P4 under the [whole-stack authorization](ORCHESTRATOR.md). This owner-control gate must pass before P6 activity projection.

## Prompt

Read the Stack 2 index, orchestrator, S2-P1 through P4 receipts, `docs/MEMORY.md`, `docs/CONTEXT.md`, `docs/CONFIG.md`, `docs/TOOLS.md` and current source. Inspect `src/context/engine.rs` (Ctrl+F `pub(crate) fn list_page` and `pub(crate) fn forget`), `src/protocol.rs` (Ctrl+F `MemoryDelete`), `src/ipc.rs` (Ctrl+F `Request::MemoryDelete`), `src/commands.rs` (Ctrl+F `memory`) and the existing Slint memory inspector. Expose bounded inspect/search and explicit correction/confirmed forget to the owner through the existing same-user CLI/IPC path. Extend the Slint inspector only as needed for a usable correction/forget control; avoid a settings redesign. These operations are not model-facing tools.

Use the P4 engine lifecycle and provenance contract. A correction must name its source and replacement; the UI must show which ID it changes. Destructive forget retains one-use same-socket approval and visible confirmation; replay, denial and failed transactions leave context unchanged. Define and enforce count/age/byte limits for document kinds introduced by Stack 2, plus a conservative total store limit; full observation/consolidation retention settings remain for later stacks. Disabled mode addresses its transient engine, private turns leave no searchable record, and an old v1 disk file is never opened as active context. Explain that SQLite deletion does not erase backups or filesystem remnants.

## Acceptance and boundary

Use isolated IPC, CLI/Slint-source and fake-provider fixtures. Verify bounded previews/frames, exact ID and provenance display, successful correction and forget in the next prompt and after restart, denied/replayed/unauthorized control requests, safe failure rollback, expiry distinct from explicit forget, storage limits, private absence and no disk creation in disabled mode. Do not access the owner's live database or claim native desktop behavior from source tests. Keep tests proportionate to the privacy and deletion risks.

Write `docs/tasks/mvp5/qualification/stack-02-p05.md`. Commit only this boundary's files and receipt as `MVP5 S2 P5: expose owner context controls`. Stop if a control can leak or resurrect forgotten information; otherwise continue to S2-P6.

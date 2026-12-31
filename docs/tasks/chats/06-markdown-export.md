# 06 — Previewable Idea Miner Markdown export

## Outcome and Rust concept

The owner selects a chat or specific eligible turns, previews the exact Markdown, and saves it to a chosen local file for later Idea Miner extraction. This teaches safe serialization and side-effect boundaries: exported data leaves the database's deletion control.

## Read set and ownership

Require accepted [05](05-owner-controls.md). Read [CHATS.md](../../CHATS.md), [TOOLS.md](../../TOOLS.md), `src/protocol.rs` (Ctrl+F `MemoryListScoped`), `src/desktop/mod.rs` (Ctrl+F `rfd::FileDialog`), `src/tools/write.rs` (Ctrl+F `create_new(true)`), plus Idea Miner's `README.md` (Ctrl+F `raw/`) and `docs/architecture.md` (Ctrl+F `## User`) from an available authorized local checkout. Treat Idea Miner as a consumer; do not edit or launch it in this prompt.

## Implementation boundary

- Define a versioned, bounded Markdown file shape: title, brain/chat identity, UTC export time, stable turn IDs/timestamps, exact `## User` and `## Assistant` speaker headings, readable text and an explicit completeness/omission summary. Escape content that could forge speaker headings, metadata or turn boundaries while retaining a faithful readable transcript. Keep stable line positions for Idea Miner citations. Do not include model system/developer instructions, raw tool messages/results, approvals, partial STT, raw audio, screenshots or transient visual answers.
- Export only eligible current completed pairs. Private/deleted/expired/forgotten turns cannot be selected. Tool-backed final answers may contain quoted private files: omit those pairs by default; allow an explicit reviewed per-export inclusion choice with an exact preview. A retention gap is shown as a gap, never silently filled or called complete.
- Preview through bounded typed IPC without writing. On explicit Save, recheck brain/chat/turn IDs and revisions, render the same bytes or require a new preview if inputs changed, then write only to the owner-selected local path with size cap, private permissions, no symlink traversal and no silent overwrite. Complete the file atomically; failure leaves no misleading partial source. State clearly that later chat deletion does not remove this external copy. Do not import into Idea Miner, start extraction or write into `raw/` without the user's chosen path.

## Checks and gate

Fixture exports cover Unicode, multiline text, speaker-heading injection, quoted code, duplicate titles, long answers, selection order, tool-backed default omission/inclusion, retention gaps, changed/deleted turn after preview, private and screen-derived absence, symlink/directory/existing-file targets, interrupted write and size limit. Compare preview bytes to saved bytes. Where the local Idea Miner adapter is available, run its source parser against a disposable exported fixture and assert exact path/line/speaker citations; parser compatibility is distinct from live extraction quality. Stop on a privacy leak, silent overwrite, incomplete file called complete or citation misattribution.

Write a receipt and commit an accepted boundary as `chats 06: export reviewed transcripts as Markdown`.

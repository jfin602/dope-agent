# Chats 06 — previewable Markdown export

Status: **source/fixture PASS; Idea Miner parser PASS; native export UI OPEN**, 2026-12-31. Base: `0bae84d` (`chats 05`). Head: the `chats 06: export reviewed transcripts as Markdown` commit containing this receipt on `codex/chats-transcripts`.

## Change and ownership

- The selected brain's context engine renders at most 128 KiB of versioned Markdown from eligible, current, completed user/final-answer pairs. It keeps stable turn IDs, UTC timestamps and line-numbered turn indexes. Source lines are quoted so text that looks like a speaker heading cannot forge one. Lines wrap within Idea Miner's minimum excerpt size. The file states chat completeness, export completeness, selected count, known unsaved gaps and tool/ineligible omissions. A selected subset or omission is never labeled a complete export.
- Tool-backed pairs are omitted by default. The owner may explicitly include them for one export after viewing exact bytes. Private, screen-sourced, forgotten, expired and deleted rows cannot enter the output. Raw tool protocol, provisional speech, audio, images and system instructions are not read by the renderer.
- CLI and Slint request an exact, chunked preview. The desktop checks the preview hash and binds Save to the same visible brain, chat, turn choice and inclusion choice. A changed source, selection or epoch requires a new preview. CLI Save displays the exact preview and requires an interactive `yes`. The daemon re-renders on each read and Save.
- Save writes only to an explicit absolute `.md` path, opens each directory without following links, creates a private `0600` temporary file, syncs it, and publishes with no-replace rename. An interrupted write leaves no partial destination. Existing files, linked directories/files and directory targets fail. The UI and file say this external copy remains after chat deletion. No Idea Miner import or launch occurs.

## Assertions and checks

- Renderer fixtures covered Unicode, multiline speaker injection, code, long lines and size cap; chronological selection from reversed IDs; tool-backed omission/inclusion; selected-subset and known-gap labels; private/screen source exclusion; stale, ineligible and wrong-epoch selections.
- IPC fixture read every preview chunk, compared exact bytes with the saved file, refused overwrite, rejected a changed source after preview, rejected Save after chat deletion, and confirmed the earlier external file remained. File-writer fixture covered interruption cleanup, private mode, symlink traversal and existing/directory targets.
- `DOPE_EXPORT_FIXTURE_PATH=/tmp/dope-chat-export-fixture-20261231.md CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target cargo test chat_export_preview_matches_atomic_save_and_rejects_stale_sources -- --nocapture` passed using a disposable transient engine. Direct `node --input-type=module` import of the local `/home/jfin/dev/idea-miner/public/core.mjs` parsed the exact IPC-saved fixture with `sourceLines`, `speakersFor`, `planExcerpts(lines, 1000)` and `validateResponse`. It assigned injected `> ## Assistant` to User and resolved `raw/fixture.md` citations at User L22 and Assistant L25 with no issues. This is parser compatibility, not live extraction quality.
- `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target make verify`: formatting, all-target check, strict Clippy and **442 passed, 9 ignored**. `git diff --check` passed.

The source-built export page has not yet been exercised through native clicks. Physical Cinnamon, loaded-model extraction quality, physical voice, disposable package and owner-installed profile/service remain **OPEN**. No owner database, model, audio/screen device, Idea Miner project, installed service, deployment or remote was used.

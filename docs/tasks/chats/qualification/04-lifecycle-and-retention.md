# Chats 04 — transcript lifecycle and private isolation

Status: **source/fixture PASS**, 2026-12-31. Base: `7fd44db` (`chats 03`). Head: the `chats 04: enforce transcript lifecycle and private isolation` commit containing this receipt on `codex/chats-transcripts`.

## Change and ownership

- Schema 14 adds per-chat working-context cutoff and unsaved-gap count. The v13 upgrade adds metadata without changing surviving exchange IDs, payloads or keyed retry receipts. An injected late migration failure rolls back both schema and version. Older fixtures were updated to reconstruct their actual earlier schema.
- The per-brain completed-turn limit defaults to 500 and accepts a configured 10–500 range. The existing 112 MiB logical document-payload cap remains. At capacity, a completed answer is delivered with a **Not saved** notice and increments the active chat's incomplete-gap status; no transcript row is pruned. Existing turns survive a lower configured limit. Per-brain usage is exposed in chat status.
- Archive changes list prominence only. Clear working context leaves transcript rows but excludes earlier dialogue from later recent and raw-recall prompts. Deleting the exact active chat checks brain/chat/epochs and an exact ID confirmation at IPC, waits for turn settlement, and transactionally removes its exchanges and dependent provenance/FTS. A replacement chat is selected or created. SQLite journals, external backups and future exports are outside logical deletion; no cryptographic erasure claim is made.
- Private Ask now reuses one bounded 16-turn RAM engine until close or chat/brain switch; daemon restart also drops it. The private engine is separate from durable General/project context, saved-memory recall and maintenance. Chat status exposes whether it is active. A full private RAM transcript gives a visible unsaved notice.

## Assertions and checks

- A small two-chat fixture filled all 10 allowed turns; the next save failed atomically, both chat transcripts and older search remained intact, and the actual IPC Ask returned the model answer marked **Not saved**. Reopening the database retained the gap status but not that unsaved turn. Archive retained content; clear retained records while stopping prompt recall; delete removed dependent facts and search while preserving independent sources. Injected delete failure rolled back the whole transaction; stale maintenance could not resurrect deleted content.
- Actual IPC fake-provider requests showed the second private turn receiving the first private turn, normal Ask receiving neither, and private Ask after close starting empty. Durable database and FTS contained only the normal turn. A router fixture checked private history disposal on chat and brain switch. Exact delete confirmation, stale epoch and wrong target tests passed.
- `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target make verify`: formatting, all-target check, strict Clippy and **434 passed, 9 ignored**. `git diff --check`: passed. Two parallel IPC fixtures initially reused the same fixed turn keys, giving expected duplicate-in-progress responses; the new fixtures now use distinct keys and the full gate passes.

Evidence tier: source/fixture PASS. Slint controls and external Markdown export remain for boundaries 05–06. Native desktop, loaded model, physical voice, installed service and owner-profile behavior remain **OPEN**. No real profile database, device, installed daemon, remote or deployment was used.

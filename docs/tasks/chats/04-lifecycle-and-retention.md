# 04 — Honest retention, deletion and private chats

## Outcome and Rust concept

The user can archive, delete or clear a chat without hidden context resurrection. Reaching storage limits does not silently shorten another chat, and a private chat supports multiple turns only in RAM. This teaches bounded storage, provenance cleanup and ownership of disposable state.

## Read set and ownership

Require accepted [03](03-context-selection.md). Read [CHATS.md](../../CHATS.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md), `src/context/engine.rs` (Ctrl+F `MAX_DOCUMENTS` and `pub(crate) fn commit_exchange`), `src/context/engine/derived.rs` (Ctrl+F `delete_subtree` and `clear_working_context`), the private Ask route (Ctrl+F `PrivateAsk` in `src/protocol.rs`) and maintenance/job scheduling. Inventory actual physical and logical limits before choosing a bounded replacement.

## Implementation boundary

- Replace current oldest-first pair pruning before exposing durable transcript completeness. Define explicit bounded per-brain turn and byte limits with a documented default, safe configurable range and visible usage. Existing surviving pairs remain unchanged in migration. Reaching a limit returns the answer with a visible **not saved** result and reason; no older chat silently loses turns. A DB error must not claim the turn was saved. Show retention/completeness status per chat; mark historical or explicit gaps truthfully.
- Archive only changes list prominence. Clear working context changes prompt eligibility, not transcript rows. Deleting a chat requires exact brain/chat/epoch confirmation, serializes with turns and maintenance, removes its eligible exchanges, and invalidates FTS, corrections, facts, summaries, curated claims and queued jobs whose provenance depended on them. Preserve surviving independent sources; do not promote a derived claim with broken lineage. Rebuild caches from surviving authority.
- Extend the current isolated private-turn mechanism to one bounded, multi-turn private chat in RAM. It lives only until explicit close, switching away or daemon restart. No durable chat metadata, exchange, index, maintenance input, raw log, export, saved-memory or other-chat attachment. Private chat status is obvious in UI/API; no durable General/project store is touched merely to create it.
- Keep deletion/forget semantics distinct from an external export. State SQLite journal/backup recovery limits without claiming cryptographic erasure.

## Checks and gate

At a deliberately small fixture limit, fill two chats and assert that an attempted next save leaves both transcripts unchanged, returns **not saved**, and does not enter later prompts after restart. Verify archive retains content, clear retains saved content, delete removes exact chat and dependent retrieval/curated content, queued stale maintenance cannot resurrect it, multi-source facts do not claim missing evidence, and rollback leaves everything intact on injected failure. Exercise multiple private turns through the actual Ask path, then close/restart and assert absence from disk, FTS, logs, prompts and export eligibility. Stop on silent pruning, private persistence or descendant resurrection.

Write a receipt and commit an accepted boundary as `chats 04: enforce transcript lifecycle and private isolation`.

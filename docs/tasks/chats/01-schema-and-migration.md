# 01 — Chat identity and lossless legacy migration

## Outcome and Rust concept

An existing disposable General or project brain opens with all surviving eligible exchanges assigned to one **Earlier conversation** chat. A new brain has one default chat. Stable record IDs, content, corrections, learning notes and source edges survive. This teaches versioned migration and transactional identity: a chat is a grouping within the existing database, not a replacement authority.

## Read set and ownership

Read [CHATS.md](../../CHATS.md), [MEMORY.md](../../MEMORY.md), [CONTEXT.md](../../CONTEXT.md), [CONFIG.md](../../CONFIG.md) and current `src/context/engine.rs` (Ctrl+F `const VERSION:` and `const SCHEMA:`), `src/context/engine/derived.rs` (Ctrl+F `delete_subtree`), `src/projects/selection.rs` (Ctrl+F `pub(crate) struct BrainRouter`), and actual migration tests. Record which versions the current code accepts before editing. One engine/schema writer owns this boundary.

## Implementation boundary

- Add the smallest versioned relational chat metadata and exchange membership in each current brain. Define stable opaque chat IDs, title, creation/update order, active/archive status, saved-memory preference and completeness marker without duplicating exchange payloads. Chat IDs are unique within a brain; every public reference must also carry brain identity. Define the default/last-active chat state in the same authority, with General restart and project-reselection behavior from the contract.
- Migrate each supported prior schema transactionally. Backfill surviving eligible exchanges into Earlier conversation in original ID order; preserve existing IDs, payload bytes, revisions, FTS and source edges. Do not fabricate missing turns or recover historically pruned records. Unknown schema or malformed membership fails closed and leaves original data intact. Keep old project registry metadata out of chat memory.
- Provide narrow engine operations to create/list/inspect chats and resolve membership for later prompts. Do not yet expose source-level chat management to users or change automatic prompt selection in this boundary. Add schema comments explaining membership and deletion invariants.

## Checks and gate

Use disposable General and A/B fixtures for each recognized prior version, including corrections, derived facts, project notes and duplicate integer IDs across brains. Compare pre/post stable IDs, exact exchange text, counts, lineage and FTS eligibility; reopen after migration, repeat open idempotently, and inject a migration failure to prove rollback. Check new General persistence-off uses only `:memory:` and creates no disk file. A missing historical pair is a documented gap, not a fabricated row. No owner store is opened. Stop on loss, duplicate membership, unknown-version reset or cross-brain association.

Write a receipt and commit an accepted boundary as `chats 01: add chat identity and migrate eligible history`.

# 03 — Same-chat context and controlled saved memory

## Outcome and Rust concept

New Chat produces a genuinely fresh conversational prompt. A chat can separately use eligible same-brain saved knowledge, and the user can attach selected turns from another chat for one request. This teaches filtered database reads and immutable bounded snapshots: storage does not decide prompt membership by itself.

## Read set and ownership

Require accepted [02](02-turn-routing.md). Read [CHATS.md](../../CHATS.md), [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), `src/context/engine.rs` (Ctrl+F `pub(crate) fn recent_exchanges` and `pub(crate) fn project_activity`), `src/context/engine/derived.rs` (Ctrl+F `eligible_derived` or the current eligible-recall method), `src/inference/mod.rs` (Ctrl+F `project_activity`) and `src/context/context_budget.rs` (Ctrl+F `headroom`). Inspect every retrieval entrypoint, not only FTS.

## Implementation boundary

- Filter recent raw exchanges, activity routing and FTS-based raw recall by active chat. Do not let a same-brain A→B→A topic return silently reinsert B's raw dialogue into A. Keep the entire latest request and the existing tool-backed exclusions.
- Implement the visible per-chat **Use saved memory** policy in snapshot assembly. On, it admits eligible same-brain corrections, derived facts and current curated knowledge according to provenance/permission/budget, while excluding other chats' raw pairs. Off, it excludes prior saved facts, source-derived claims and curated documents but retains active-chat dialogue and fresh authorized current-turn evidence. The global General persistence flag remains separate. A project still receives trusted Mentor policy with saved memory off.
- Add a one-request explicit reference to another non-private chat or selected turns in the *same brain*. Validate identity, existence, revision, lifecycle and current privacy/permission at admission and snapshot use. Include only bounded excerpts as labeled untrusted evidence; do not copy them into the active chat or persist a permanent link. If a selected turn is deleted or expires before snapshot construction, fail or omit it visibly rather than substituting another.
- Build an immutable snapshot under the existing token budget. Record selected IDs/reasons and exclusion counts without exposing text in ordinary diagnostics. No cross-brain search, second cache authority or model-authorized context selection.

## Checks and gate

Capture real text and streamed Ask provider inputs. Assert exact present/absent IDs for chat A→B→A, saved memory on/off, explicit one-request attachment then next-request absence, General/project A/project B isolation, stale/deleted/expired/private/tool-backed material, and current-turn authorized file evidence. Test a prompt near the budget and confirm the latest request is complete while optional evidence trims first. A new chat containing another chat's raw pair without explicit reference is FAIL.

Write a receipt and commit an accepted boundary as `chats 03: select bounded chat context and saved memory`.

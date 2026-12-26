# Stack 2 — useful recall

Status: prompts prepared from the accepted Stack 1 source and receipts; no Stack 2 implementation or qualification is claimed. Use the [Stack 2 orchestrator](ORCHESTRATOR.md) for a whole-stack authorized run. It advances through six committed boundaries only while each gate passes.

Stack 1 ends at commit `0f410a2` on `codex/mvp5-s1-p1`: the version-5 `ContextEngine` stores exchange documents, validates an exact schema fingerprint, supplies up to 16 recent exchanges, isolates private turns, and exposes active-store list/forget. Its [P1–P4 receipts](../../qualification/stack-01-p04.md) establish source and isolated-fixture PASS, not live-model, physical voice, desktop or installed acceptance. The owner released the older v1 transcript and IDs; v1 files remain rejected unchanged. Stack 2 must preserve existing **version-5** documents during its own schema upgrade.

| Prompt | User-visible increment | Boundary gate |
| --- | --- | --- |
| [S2-P1 — versioned FTS foundation](01-versioned-fts-foundation.md) | Existing new-store records become safely searchable | Transactional v5 upgrade/backfill, stable IDs/payloads, FTS/delete consistency, rollback and v1 rejection |
| [S2-P2 — eligible ranked retrieval](02-eligible-ranked-retrieval.md) | An older relevant user statement can be found | Bounded deterministic ranking, source/scope eligibility, safe queries, stable ties and no private/stale results |
| [S2-P3 — bounded prompt snapshots](03-bounded-prompt-snapshots.md) | Normal text and voice Ask can use relevant older evidence | Exact captured prompts, complete latest request, tool/output budget, no stale tool-backed evidence or engine lock over inference |
| [S2-P4 — correction lifecycle](04-correction-lifecycle.md) | A corrected fact cannot silently reappear in recall | User-authored correction records, provenance, revisions, FTS/snapshot invalidation |
| [S2-P5 — owner controls and bounds](05-owner-controls-and-bounds.md) | The owner can inspect, search, correct and forget remembered information | Authenticated CLI/Slint controls, confirmed side effects, bounded storage and restart safety |
| [S2-P6 — living activity context](06-living-activity-context.md) | A → B → A returns to relevant context without selecting chats | Deterministic scope routing, bounded on-demand projection, uncertainty and correction/forget safety |

## Starting source and authority

- `src/context/engine.rs` — Ctrl+F `const VERSION`: version-5 exact schema and `validate_existing`; Ctrl+F `pub(crate) fn recent_exchanges`: normal context read; Ctrl+F `pub(crate) fn forget`: transactional delete.
- `src/context/agent_context.rs` — Ctrl+F `fn build_prompt_inner`: pure per-turn formatter; its current newest-first loop stops at the first optional exchange that does not fit.
- `src/inference/mod.rs` — Ctrl+F `ask_selected_inner`: ordered Ask, engine snapshot, provider work and eligible commit.
- `src/protocol.rs` — Ctrl+F `MemoryDelete`: existing owner control messages. `src/ipc.rs` — Ctrl+F `Request::MemoryDelete`: approval and dispatch.

Read the current checkout rather than assuming these anchors remain unchanged. The accepted [Stack 1 lifecycle contract](../01-data-and-authority/contract.md), [CONTEXT.md](../../../../CONTEXT.md), [MEMORY.md](../../../../MEMORY.md), [TOOLS.md](../../../../TOOLS.md), [VOICE.md](../../../../VOICE.md), [PRINCIPLES.md](../../../../PRINCIPLES.md) and [COURSE.md](../../../../COURSE.md) govern every boundary. Keep one SQLite authority, the locked opt-in path, disabled `:memory:` mode, isolated private turns, approved actions and the complete latest request. Search indexes and snapshots are derived, not permission grants or extra memory stores.

## Release to Stack 3

All six boundary receipts and commits must show source/isolated-fixture PASS. A relevant old user statement and A → B → A must work; unrelated, expired, superseded, forgotten, private and unauthorized material must be absent; corrections must invalidate dependent retrieval; the latest request and required tool protocol must fit or fail explicitly. Live-model and installed evidence stay separately open unless actually run with authorization. Screen capture, multimodal inference, background scheduling and model-generated memory writes are outside Stack 2.

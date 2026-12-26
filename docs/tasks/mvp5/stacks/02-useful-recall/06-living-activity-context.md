# S2-P6 — living activity context

Status: prepared, not executed. Continue automatically from accepted S2-P5 under the [whole-stack authorization](ORCHESTRATOR.md). This is Stack 2's release boundary.

## Prompt

Read the Stack 2 index, orchestrator, S2-P1 through P5 receipts, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/PRINCIPLES.md` and current source. Inspect `src/context/engine.rs` (Ctrl+F `pub(crate) fn recent_exchanges` and the new retrieval/control methods), `src/inference/mod.rs` (Ctrl+F `ask_selected_inner`) and the snapshot formatter. Add deterministic activity/topic scope tracking **inside the same context engine** so a user can discuss A, switch to B and later return to A without a chat selector. Use explicit user references and eligible source IDs; classify inferred intent as uncertain. Do not infer screen or app activity that was not observed with permission.

Build a bounded **read-only, on-demand** working projection from eligible document IDs and revisions. It is not a separate mutable history or an automatic derived write. Coalesce duplicates, keep unresolved explicit objectives, and distinguish a new topic from a return to one already discussed. Recheck source revision, expiry, correction and forget status before adding projection content to a prompt. Ambiguous references should be qualified or ask the user, not fabricate context. Keep no background reasoning loop, automatic model extraction, desktop capture, mandatory chat selector, second database or action authority in this boundary.

## Acceptance and release

Use isolated engine and fake-provider fixtures with clearly distinct A/B topics and an A → B → A return. The captured prompt should include relevant A evidence on return, exclude B-only and unrelated archives, retain the latest request and fit the budget. Test ambiguous references, tied timestamps, correction of a source fact, source expiry, forget cascade, stale source revision, private turn isolation, **empty** context after disabled-mode daemon restart, retained context after persistent restart and text/streamed-voice parity. No stale or deleted source may reappear through the projection or FTS. Measure isolated retrieval/assembly overhead and document limits.

Write `docs/tasks/mvp5/qualification/stack-02-p06.md` with each S2 gate, commit ID and the Stack 3 handoff status. Update only directly relevant current docs to describe implemented behavior without retroactively accepting live/installed gates. Commit this accepted boundary as `MVP5 S2 P6: resume living activity context`. If any P1–P6 safety or relevance gate remains partial/failed, stop and keep Stack 3 held. Otherwise report Stack 2 source qualification and the remaining live/installed evidence separately.

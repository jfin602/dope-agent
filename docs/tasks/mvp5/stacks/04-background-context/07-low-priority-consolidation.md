# S4-P7 — low-priority consolidation

Status: prepared, not executed. Continue from accepted P6 under the [whole-stack authorization](ORCHESTRATOR.md); commit before P8.

## Prompt

Read the Stack 4 index/orchestrator, P1–P6 receipts, `docs/MEMORY.md`, `docs/CONTEXT.md`, `docs/TOOLS.md` and source. Inspect `src/context/engine.rs` (Ctrl+F `pub(crate) fn project_activity`, `pub(crate) fn correct` and the P4 derived records), the P1 coordinator and P6 proposal validator. Start with deterministic bookkeeping of eligible old source IDs/revisions, then perform only a bounded maintenance unit when interactive and observation work are idle. Propose an episode summary, attributed knowledge or explicit-objective task in the **same engine**. Keep model-generated interpretations uncertain and distinguish direct user statements from model inference. A task record is context, never permission for an autonomous action.

Use a tiny structured proposal vocabulary with no action-tool schemas. Validate provenance, current source revisions, correction/forget state, private absence and retention before transactionally replacing a derived record; additionally validate capture/storage grant identity/epoch and scope for observation-derived sources, including P5 explicit reuse edges. Coalesce repeated summaries and make retries idempotent; do not resummarize the entire store on every turn. Yield between units, cap queue/work/cadence and back off after failure. A revoked observation may remain owner-inspectable but cannot feed new summaries or normal prompts. A new summary from only pre-clear ancestors stays outside implicit current context, even when its own ID is above the clear cutoff. Do not hold engine/job locks across provider I/O. No second model instance, transcript store or background agent loop.

## Acceptance and boundary

Fake-provider fixtures cover explicit user objective versus inferred issue, repeat idempotence, source correction/forget/expiry, revoke/restart and explicit selected reuse, clear followed by consolidation, private absence, failed/cancelled unit, restart, malformed proposal, count/age/byte retention and interactive arrival at each work boundary. Compare exact provider prompts before/after forget and prove no resurrected source through FTS or derived projection. Record bounded queue depth, unit duration and fixture Ask interference. Do not claim live-model quality or native resource impact from fixtures.

Write `docs/tasks/mvp5/qualification/stack-04-p07.md`. Commit only this boundary as `MVP5 S4 P7: consolidate eligible context safely`. Stop on stale or unbounded maintenance; otherwise continue to P8.

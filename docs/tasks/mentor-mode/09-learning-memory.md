# 09 — Project learning continuity in the sole context engine

## Objective and visible outcome
When a user returns to Project A, Mentor Mode can recall that project's objectives, prior hints, learner attempts and verified progress with provenance. Project B and General do not retrieve those records. Users can inspect, correct and forget them in the selected brain.

## Prerequisites and read set
Require accepted [03](03-mentor-routing-and-memory.md), [05](05-workspace-read-grants.md), [06](06-mentor-teaching.md) and the MVP 5 [07 controls/consolidation](../mvp5/07-consolidation-and-controls.md) or an accepted equivalent. If the engine lacks document provenance, correction, forget and retention, stop BLOCKED; do not add a teaching database or ad hoc v1 columns. Read root [AGENTS.md](../../../AGENTS.md), [PROJECTS.md](../../PROJECTS.md), [MENTOR.md](../../MENTOR.md), [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [COURSE.md](../../COURSE.md), [TOOLS.md](../../TOOLS.md) and [stack README](README.md). Inspect actual engine schema/API, inference commit and memory controls.

## Record and retrieval contract
- Use the common per-brain engine for eligible project objective, exercise, hint, user attempt, diagnostic outcome, unresolved question, preference and user-confirmed checkpoint records. Attach source type, project/brain ID, time, revision/file reference where allowed, and verification status. A model inference is never a verified test or mastery claim.
- Scope retrieval, FTS, consolidation, retention and derived records to the selected brain and epoch. A background job may not switch brains or revive forgotten/obsolete evidence. Do not copy General/A/B records, raw source, audio, screenshot, secrets or full terminal output into a project store by default.
- Private turns use isolated transient context. General persistence opt-in does not control project persistence. Inspection/correction/forget/delete visibly name the selected brain and invalidate all dependent index/summary paths. Use branch-specific record IDs and accepted source revisions; stale file evidence should be marked stale or excluded.
- Preserve the latest user request and existing bounded model context. Do not create a second learning history or silently advance the learner's course checkpoint. Where a verified diagnostic exists, record actual command/profile/exit outcome, not an unverified model summary.

## Tests and acceptance
In fixture General/A/B DBs, insert same-text but distinct-provenance objectives and attempts. Assert A-only FTS/prompt/inspection, B/General absence, A→B→General→A restart continuity, private nonpersistence, correction/forget invalidation, retention, stale revision, aborted turn, late background result and duplicate integer IDs across brains. Include migration copy/rollback tests for relevant schema changes. A real learner exercise, live model and installed service remain separate gates; no fixture can prove teaching quality or native UI.

## Ownership, documentation and commit
One engine/inference writer owns document types, retrieval/commit and selected-brain controls. Serialize with 08 because both touch inference; runner-only 07 may overlap. Comment provenance and invalidation rules. Update [MENTOR.md](../../MENTOR.md), [MEMORY.md](../../MEMORY.md), [CONTEXT.md](../../CONTEXT.md), [COURSE.md](../../COURSE.md), [PROJECTS.md](../../PROJECTS.md) and README with actual status. Commit as `mentor 09: retain verified project learning` with focused tests and data-integrity receipt.

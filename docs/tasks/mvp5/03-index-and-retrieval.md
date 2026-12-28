# FTS5, ranking and bounded prompt snapshots

Status: planned; run only with explicit implementation authorization.

Read [root AGENTS.md](../../../AGENTS.md), [context contract](../../CONTEXT.md), [memory contract](../../MEMORY.md), [architecture](../../ARCHITECTURE.md), [config](../../CONFIG.md), [tools](../../TOOLS.md), [voice](../../VOICE.md) and [stack](README.md). Inspect current source and preceding receipts. Keep unrelated changes, learner checkpoint, existing privacy/approval controls and historical qualification records intact.

## Scope

Add transactional rebuildable FTS5 plus metadata/time/scope indexes, parameterized queries, stable ranking, candidate caps, deduplication and source eligibility. Retrieval must be bound to a single active brain/SQLite connection; a project scope within one combined database is **not** a substitute for the future physical per-project stores. See [PROJECTS.md](../../PROJECTS.md). Build immutable snapshots within existing budget including tools and output reserve. Support temporal and activity scope, explicit recall and A→B→A; exclude unauthorized/expired/forgotten records, stale tool-backed content and unrelated archives. Keep latest request whole.

## Acceptance

Fixtures for older relevant fact, lexical match, ambiguous topics, recency ordering, Unicode/oversize, index updates/deletion, private absence, stale tool restriction and exact captured provider prompts; measure retrieval overhead.

Run proportionate focused tests and source verification in isolated profiles. Record command, commit, results, unsupported capabilities and failures in a new qualification receipt. Do not access the real user store, capture the real screen or install/restart services without applicable consent. Stop at this boundary; commit only this task's changes if authorized. No future exercise implementation or retroactive learner passes.

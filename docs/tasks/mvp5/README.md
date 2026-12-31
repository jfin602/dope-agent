# MVP 5 — unified context engine implementation stack

Status: owner-approved architecture, implementation prompts prepared 2026-12-26; no task executed. Read [AGENTS.md](../../../AGENTS.md) and [CONTEXT.md](../../CONTEXT.md). The learner checkpoint remains MVP 4.1; original P7 and managed speech qualification remain separate. Do not equate a documentation approval with implementation authorization.

Run in order, one task at a time. Eight implementation tasks group the eleven course lessons; each produces a bounded source slice, tests and evidence. Stop on failed safety/migration gates; native/live gates may be blocked by unavailable devices/providers and must be recorded, not claimed passed.

| Task | Deliverable |
| --- | --- |
| 01 | [Document schema and v1 migration](01-document-schema-and-migration.md) |
| 02 | [Single authoritative context engine](02-single-authority.md) |
| 03 | [FTS5, ranking and bounded prompt snapshots](03-index-and-retrieval.md) |
| 04 | [Living context and permissioned X11 capture](04-working-context-and-capture.md) |
| 05 | [Multimodal Gemma request path](05-multimodal-provider.md) |
| 06 | [Event-driven observation and interactive priority](06-background-scheduler.md) |
| 07 | [Consolidation, provenance and complete controls](07-consolidation-and-controls.md) |
| 08 | [Integrated context and desktop qualification](08-qualification.md) |

One shared SQLite **engine/schema** for each brain and no independent transcript buffer, vector store or required embeddings. Owner refinement 2026-12-27 introduces *intentional physically separate SQLite DBs* for the general assistant and each registered project, with strict cross-brain isolation; see [PROJECTS.md](../../PROJECTS.md). This does not authorize implementing the [Project Mentor Mode task stack](../mentor-mode/README.md) as a side effect of MVP 5. Keep persistent storage opt-in, screen awareness off by default and separately permissioned from persistence, private state isolated, screenshots/audio transient, and one configured reasoning model with interactive priority. Do not hold DB locks across inference. Preserve the existing safe tool loop, cancellation, text fallback, and existing v1 data. MVP 6 and companions remain later.

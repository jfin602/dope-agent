# Stack 1 — data and authority

Status: S1-P1 through P4 source boundaries accepted under the owner's explicit whole-stack authorization. [Receipts](../../qualification/) distinguish fixture/source evidence from live and installed gates. This stack replaces the disposable v1 transcript and five-exchange buffer with one fresh daemon-owned SQLite context engine. The user-visible source result is shared text/voice context, safe new-store restart recall and an explicit private turn. An old real database is left untouched until a separate operator action. Indexed long-term retrieval belongs to Stack 2.

Run through the [grand orchestrator](../../GRAND-ORCHESTRATOR.md). Each prompt is a separate boundary; review its evidence and commit before the next. The owner retains lesson-code ownership unless they explicitly authorize direct implementation.

| Prompt | Deliverable | Boundary gate |
| --- | --- | --- |
| [S1-P1 — baseline and lifecycle contract](01-baseline-and-lifecycle.md) | Reviewable source trace and fresh-store lifecycle decisions | No blocking ambiguity about authority, identity, legacy rejection and private lifetime |
| [S1-P2 — fresh document schema](02-fresh-schema.md) | Versioned document schema and safe legacy-file rejection | New-store creation/reopen, rollback and private path checks |
| [S1-P3 — one engine cutover](03-one-engine-cutover.md) | Same engine for persistent and in-memory normal turns; no independent `AgentContext` history | Text/voice integration, atomic settlement, no disk on disabled mode |
| [S1-P4 — private turns and controls](04-private-turns-and-controls.md) | Explicit isolated private Ask and new-store control/restart regression | Private absence, forget immediacy, tool/cancellation safety, no second authority |

## Historical source starting points for the original prompts

- The former `src/memory.rs` held v1 schema, private open, 500-pair retention and list/delete IDs. It was removed in S1-P3.
- `src/context/agent_context.rs` — Ctrl+F `pub(crate) struct AgentContext`: current per-turn prompt snapshot formatter.
- `src/context/engine.rs` — Ctrl+F `pub(crate) fn commit_exchange`: current version-5 authority.
- `src/config.rs` — Ctrl+F `pub(crate) fn start_memory`: active engine selection.
- `src/inference/mod.rs` — Ctrl+F `if persistable`: final engine commit.
- `src/ipc.rs` — Ctrl+F `Request::Ask`: typed Ask and owner-only memory control paths.

Read current source and [CONTEXT.md](../../../../CONTEXT.md), [MEMORY.md](../../../../MEMORY.md), [CONFIG.md](../../../../CONFIG.md), [TOOLS.md](../../../../TOOLS.md), [VOICE.md](../../../../VOICE.md), [COURSE.md](../../../../COURSE.md) and [PRINCIPLES.md](../../../../PRINCIPLES.md) at each prompt. Source paths and behavior can drift; this index is a starting point, not proof of current code or a passed lesson.

## Stack release

Only release Stack 2 when P1–P4 receipts and scoped commits show: fresh schema validates and rejects an old file unchanged; failed creation/commit rolls back; enabled and disabled modes use the same schema; no independent mutable history remains; cancelled/failed turns are not durable successful pairs; private turns cannot enter normal memory, retrieval or logs; new inspect/forget, tool-backed exclusions and request ordering work. Keep native/live-model and installed acceptance distinct from these source gates.

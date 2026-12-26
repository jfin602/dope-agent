# Stack 1 — data and authority

Status: four prompts prepared; none executed. This stack turns the v1 transcript plus separately mutable five-exchange history into one daemon-owned SQLite context engine. The user-visible result is that recent voice and text conversations keep working through one authority, with safe restart recall and an explicit private turn. Indexed long-term retrieval belongs to Stack 2.

Run through the [grand orchestrator](../../GRAND-ORCHESTRATOR.md). Each prompt is a separate boundary; review its evidence and commit before the next. The owner retains lesson-code ownership unless they explicitly authorize direct implementation.

| Prompt | Deliverable | Boundary gate |
| --- | --- | --- |
| [S1-P1 — baseline and lifecycle contract](01-baseline-and-lifecycle.md) | Reviewable source trace, v1-to-document map and decision on session-only turns | No blocking ambiguity about authority, IDs, failure and private lifetime |
| [S1-P2 — document schema and migration](02-schema-and-migration.md) | Versioned document schema and transactional v1 migration | Exact fixture preservation, rollback, private path checks and reopen |
| [S1-P3 — one engine cutover](03-one-engine-cutover.md) | Same engine for persistent and in-memory normal turns; no independent `AgentContext` history | Text/voice prompt parity, atomic settlement, no disk on disabled mode |
| [S1-P4 — private turns and parity](04-private-turns-and-parity.md) | Explicit isolated private Ask and full control/restart regression | Private absence, delete immediacy, tool/cancellation parity, no second authority |

## Source starting points

- `src/memory.rs` — Ctrl+F `pub(crate) fn save_exchange`: v1 schema, private open, 500-pair retention and list/delete IDs.
- `src/context/agent_context.rs` — Ctrl+F `pub(crate) struct AgentContext`: current five-pair working history and prompt selection.
- `src/config.rs` — Ctrl+F `pub(crate) fn start_memory`: opt-in store open and history restore.
- `src/inference/mod.rs` — Ctrl+F `if persistable && config.memory_enabled`: final save and independent history append.
- `src/ipc.rs` — Ctrl+F `Request::Ask`: typed Ask and owner-only memory control paths.

Read current source and [CONTEXT.md](../../../../CONTEXT.md), [MEMORY.md](../../../../MEMORY.md), [CONFIG.md](../../../../CONFIG.md), [TOOLS.md](../../../../TOOLS.md), [VOICE.md](../../../../VOICE.md), [COURSE.md](../../../../COURSE.md) and [PRINCIPLES.md](../../../../PRINCIPLES.md) at each prompt. Source paths and behavior can drift; this index is a starting point, not proof of current code or a passed lesson.

## Stack release

Only release Stack 2 when P1–P4 receipts and scoped commits show: v1 IDs/timestamps/full text/tool markers preserved; failed migration leaves v1 intact; enabled and disabled modes use the same validated schema; no independent mutable history remains; cancelled/failed turns are not durable successful pairs; private turns cannot enter normal memory, retrieval or logs; existing list/delete, tool-backed exclusions and request ordering still work. Keep native/live-model and installed acceptance distinct from these source gates.

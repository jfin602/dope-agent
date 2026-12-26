# Single authoritative context engine

Status: superseded historical draft. Use the Stack 1 prompts and accepted `contract.md`; do not run this draft.

Read [root AGENTS.md](../../../AGENTS.md), [context contract](../../CONTEXT.md), [memory contract](../../MEMORY.md), [architecture](../../ARCHITECTURE.md), [config](../../CONFIG.md), [tools](../../TOOLS.md), [voice](../../VOICE.md) and [stack](README.md). Inspect current source and preceding receipts. Keep unrelated changes, learner checkpoint, existing privacy/approval controls and historical qualification records intact.

## Scope

Encapsulate storage in one reusable ContextEngine **implementation**, using the general persistent memory.db only with general opt-in and an identical schema on :memory: otherwise. Its constructor must also support independent, privately authorized project-brain DB instances in future, without a second engine implementation, shared conversation state or cross-file retrieval. See [PROJECTS.md](../../PROJECTS.md). Replace independent mutable AgentContext history and dual writes after parity tests; ensure future context instances can be partitioned by immutable brain ID so General and projects cannot share recent history; retain stateless prompt assembly and context budget. Preserve typed/streamed Ask, cancellation, tool rules, list/delete and restart behavior. Isolate private turn state from normal context; no persistent hydrate when disabled.

## Acceptance

Mock-provider text/voice equivalent Ask, recent recall, restart, disabled no-file/no-hydrate, private isolation, successful atomic settlement, failed/cancelled no durable exchange, deletion immediate and restart absence. Verify old authority no longer independently mutable.

Run proportionate focused tests and source verification in isolated profiles. Record command, commit, results, unsupported capabilities and failures in a new qualification receipt. Do not access the real user store, capture the real screen or install/restart services without applicable consent. Stop at this boundary; commit only this task's changes if authorized. No future exercise implementation or retroactive learner passes.

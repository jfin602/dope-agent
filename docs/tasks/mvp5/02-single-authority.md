# Single authoritative context engine

Status: planned; run only with explicit implementation authorization.

Read [root AGENTS.md](../../../AGENTS.md), [context contract](../../CONTEXT.md), [memory contract](../../MEMORY.md), [architecture](../../ARCHITECTURE.md), [config](../../CONFIG.md), [tools](../../TOOLS.md), [voice](../../VOICE.md) and [stack](README.md). Inspect current source and preceding receipts. Keep unrelated changes, learner checkpoint, existing privacy/approval controls and historical qualification records intact.

## Scope

Encapsulate storage in one ContextEngine, using persistent memory.db only with opt-in and identical schema on :memory: otherwise. Replace independent mutable AgentContext history and dual writes after parity tests; retain stateless prompt assembly and context budget. Preserve typed/streamed Ask, cancellation, tool rules, list/delete and restart behavior. Isolate private turn state from normal context; no persistent hydrate when disabled.

## Acceptance

Mock-provider text/voice equivalent Ask, recent recall, restart, disabled no-file/no-hydrate, private isolation, successful atomic settlement, failed/cancelled no durable exchange, deletion immediate and restart absence. Verify old authority no longer independently mutable.

Run proportionate focused tests and source verification in isolated profiles. Record command, commit, results, unsupported capabilities and failures in a new qualification receipt. Do not access the real user store, capture the real screen or install/restart services without applicable consent. Stop at this boundary; commit only this task's changes if authorized. No future exercise implementation or retroactive learner passes.

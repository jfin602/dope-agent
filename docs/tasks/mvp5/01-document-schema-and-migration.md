# Document schema and v1 migration

Status: superseded historical draft. Its v1 migration instructions conflict with the owner's fresh-store decision. Use the Stack 1 prompts and accepted `contract.md`; do not run this draft.

Read [root AGENTS.md](../../../AGENTS.md), [context contract](../../CONTEXT.md), [memory contract](../../MEMORY.md), [architecture](../../ARCHITECTURE.md), [config](../../CONFIG.md), [tools](../../TOOLS.md), [voice](../../VOICE.md) and [stack](README.md). Inspect current source and preceding receipts. Keep unrelated changes, learner checkpoint, existing privacy/approval controls and historical qualification records intact.

## Scope

Define typed document envelope, kinds, provenance metadata, bounded payload validation and schema version. Design the schema and open/migrate API so the **same context-engine implementation** can operate on the general assistant's file or any independently created project DB under the agent's private `projects/<stable-id>/memory.db` path. Do not create project files or implement the UI in this task; see [PROJECTS.md](../../PROJECTS.md). Reuse bundled rusqlite, Serde and current private path checks. Migrate v1 exchanges transactionally preserving IDs, timestamps, full text and tool_backed markers; preserve retention and legacy list/delete identity. Keep rollback journal, check JSON and FTS5 availability, reject unknown/corrupt schemas, document private backup/recovery. No live DB migration in tests.

## Acceptance

Synthetic v1 fixtures with gaps/ties and tool-backed rows migrate and reopen; content and IDs compare exactly; injected failures roll back, unknown schemas fail closed, unsafe permissions rejected. Report DB version and capabilities.

Run proportionate focused tests and source verification in isolated profiles. Record command, commit, results, unsupported capabilities and failures in a new qualification receipt. Do not access the real user store, capture the real screen or install/restart services without applicable consent. Stop at this boundary; commit only this task's changes if authorized. No future exercise implementation or retroactive learner passes.

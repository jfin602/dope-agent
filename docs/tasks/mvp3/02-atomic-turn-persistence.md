# Codex Prompt 02 — Opt-in atomic persistence of successful exchanges

**Depends on Prompt 01.** Read `AGENTS.md`, `docs/MEMORY.md`, `docs/TOOLS.md`, Prompt 01 and the latest code. Confirm its schema and public store API. **Implement only Task 02; then stop.**

## Goal

Explicitly enabled local persistence writes *one complete successful user/final-answer exchange*, atomically, for all current Ask variants. No partial pairs, no hidden collection of tool data. Preserve the ordinary in-memory experience if persistence is disabled.

## Source anchors

- `src/inference/mod.rs` — Ctrl+F `pub(crate) fn ask_selected`. This owns turn ordering, model/tool execution, and the final `append_exchange` / `append_tool_exchange`.
- `src/context/agent_context.rs` — Ctrl+F `fn append(&mut self` and `tool_exchanges`. The flag is semantically necessary for later restoration.
- `src/agent.rs` — Ctrl+F `let paths = AgentPaths::new()`; `src/ipc.rs` — Ctrl+F `fn handle_client(`; `src/config.rs` — Ctrl+F `match key {`.
- `src/memory.rs` from Prompt 01.

## Implement

1. Add an explicit memory opt-in setting, e.g. `DOPE_MEMORY_ENABLED=true` in `~/.config/dope-agent/config.env`, default **false**. Merely installing Dope Agent must not start storing conversations. Document how to enable it; do not create `memory.db` when disabled. Keep config-file parsing and validation compatible.
2. Initialize a shared store/handle at daemon startup when enabled and route it through existing daemon/IPC/inference boundaries with minimal ownership changes. `rusqlite::Connection` needs safe thread ownership, not unsynchronized references. Keep both DB mutexes and transactions **off** model HTTP, file I/O and action-approval waits.
3. Add `save_exchange` with parameterized SQL inside one SQLite transaction. Save only the original user prompt, **verified final** assistant answer, timestamp, and `tool_backed` marker. Do not persist temporary assistant `tool_calls`, `role:tool` results, read-file contents, selected paths/approval tokens or hidden request decorations by default.
4. On a complete successful turn, commit DB **before** appending the pair to working history, so a failed commit cannot be misrepresented as saved. Surface DB failure explicitly. If a previously approved `open`/`write` already ran, never retry the action to compensate for a memory failure, and do not claim it was rolled back.
5. Failed/cancelled/incomplete turns (provider error, timeout, context exhaustion or aborted approvals) must not become successful persisted exchanges. Denied side effects are not successful *actions*: explicitly decide/document whether a completed informational denial message may be recorded as a conversation turn, without falsely marking a launch/write successful.
6. Define a finite, documented first retention limit (by count or age) and protect against unbounded text payloads. Make retention deletion operate on complete exchanges only. Avoid background maintenance and large migrations.
7. Preserve `TURN_LOCK` behavior, current context budget and tool-enabled state. Do not store raw tool logs or add semantic memory.

## Tests and acceptance

- Opt-in enabled: a successful normal Ask is one durable complete pair. Tool-backed successful Ask saves only user/final answer and sets `tool_backed`.
- Disabled: existing Ask history still works and no DB creation/write occurs.
- Provider failure, aborted/denied action, timeout or malformed/incomplete response never creates a successful action record or half-pair.
- Force a SQLite transaction failure and verify rollback, clear error and no false active/durable success.
- Sequential callers preserve ordering and SQL locks are released before network/approval waits.
- Run `cargo fmt --all`, `cargo check --all-targets`, strict Clippy (`-D warnings`) and `cargo test --all-targets`.

## Stop / handoff

Commit narrowly (example `feat(memory): atomically persist opted-in completed turns`); **do not push without authorization**. Report enabled/disabled semantics, definition of successful completion, transaction/failure behavior, retention choice and tests. **Do not** implement startup hydration, memory list/delete commands or GUI changes yet.

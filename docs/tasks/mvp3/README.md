# MVP 3 — four-stage Codex implementation stack

**Status:** Task prompts only. No MVP 3 source code is implemented by adding these files. Designed against repo `jfin602/dope-agent` at commit `3deba15`, 2026-12-12.

Run **one prompt at a time**, in order, from the repository root. Codex must read `AGENTS.md` and the given prompt file, implement only that scope, run its stated checks, report actual evidence, and stop. Review/commit each task before starting the next. Never push without explicit authorization.

| Order | Prompt | Delivers |
| --- | --- | --- |
| 1 | [SQLite foundation](01-sqlite-foundation.md) | Private `memory.db` with a versioned minimal exchange schema and isolated tests |
| 2 | [Atomic turn persistence](02-atomic-turn-persistence.md) | Explicitly enabled, transactional storage of successful user/final-answer pairs |
| 3 | [Restart recall](03-restart-recall.md) | Restore at most five recent successful exchanges, preserving tool-backed markers |
| 4 | [Inspect/delete and qualification](04-controls-and-qualification.md) | Typed CLI/Slint memory controls, immediate invalidation, acceptance suite, documentation |

Example Codex instruction: *Read `AGENTS.md` and `docs/tasks/mvp3/01-sqlite-foundation.md`; implement only that task on the current checkout, run all requested checks, and report results. Do not move to Task 02.*

## Invariants across all tasks

- Locked database: `~/.config/dope-agent/memory.db`, alongside `config.env` and reserved `logs/`. IPC remains in `$XDG_RUNTIME_DIR`. Never use the caller's current working directory as the agent home.
- Existing daemon, Slint UI, typed IPC, five-exchange working context, Pi-style `read`/`inspect`/`open`/`write` tools, approval policy and turn ordering must keep working.
- Save only permitted, completed **user/final-assistant exchanges**, with `tool_backed` metadata needed to exclude old tool answers from fresh tool-enabled turns. No raw tool-call transcript, tool output, external file content, clipboard, screenshots, approval tokens or secrets implicitly copied into SQLite.
- Enforce per-user filesystem permissions (app root `0700`, database `0600`); account for corrupt/unavailable storage and avoid log leaks. The local model does not authorize memory operations.
- Do not add topic routing, FTS, embeddings, semantic facts, automatic summaries, background consolidation, unrestricted shell, a chat selector, or MVP 4 features.
- Keep source checks, deterministic tests, and real installed-daemon/desktop/provider acceptance separate.

Relevant source starting points: `src/config.rs` (Ctrl+F `pub(crate) struct AgentPaths`); `src/agent.rs` (Ctrl+F `pub fn run(&self)`); `src/inference/mod.rs` (Ctrl+F `pub(crate) fn ask_selected`); `src/context/agent_context.rs` (Ctrl+F `tool_exchanges`); `src/ipc.rs` (Ctrl+F `fn handle_client(`).

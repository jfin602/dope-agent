# Codex Prompt 03 — Bounded memory restoration across daemon restarts

**Depends on Prompts 01–02.** Read `AGENTS.md`, `docs/MEMORY.md`, the preceding prompt outputs and the latest source. **Implement only restart recall; then stop.**

## Goal

On an opted-in daemon restart, load the newest five valid completed exchanges from `memory.db` into the existing working conversation, preserving tool-backed flags and the model's context budget. Do not introduce a mandatory chat selector, a new summarizer or topic routing.

## Source anchors

- `src/agent.rs` — Ctrl+F `pub fn run(&self)`: hydration must occur before the daemon starts serving IPC.
- `src/context/agent_context.rs` — Ctrl+F `const MAX_RECENT_EXCHANGES`, `append_tool_exchange` and `build_tool_prompt`.
- `src/inference/mod.rs` — Ctrl+F `static CONVERSATION:` and `pub(crate) fn ask_selected`; avoid ad hoc reset of a test-global singleton.
- `src/context/context_budget.rs` — Ctrl+F `pub(crate) fn available_input`; `src/memory.rs` — previous store API.

## Implement

1. Query the most recent **five complete durable exchanges** by a stable monotonic ID: `ORDER BY id DESC LIMIT 5`, then reverse to chronological order in Rust before hydrating. Never load every DB row simply to trim five.
2. Hydrate a fresh `AgentContext` once per daemon startup, before handling requests. Use a small explicit load/constructor or shared-state injection seam; avoid running the same restored exchanges through the live `save_exchange` path, and avoid system message duplication.
3. Preserve **user/assistant pairs** and each `tool_backed` marker so `build_tool_prompt` continues omitting stale prior tool-backed final answers, while normal `build_prompt` retains allowed recent context. Earlier tool executions are **not** rerun or injected as tool messages.
4. Keep recent working context separate from durable history. Build all future model prompts through the existing budget, prioritizing system instructions and the untruncated latest request. Drop older *complete* pairs when necessary, never half a pair. No change to tool schema/output budgets.
5. Keep file/SQLite work outside HTTP/approval waits; do not hold long DB transactions or conversation mutex while running the model.
6. A disabled DB gives the existing in-memory-only experience. An enabled but corrupt/unavailable/wrong-version DB must raise an explicit startup error, **not** be silently replaced/erased or treated as an empty memory.
7. Ensure restart restoration happens **once** and cannot duplicate records or inflate working context, including after future deletion/reload in Task 04.

## Tests and acceptance

- Synthetic fact saved in isolated SQLite store survives close/open and fresh daemon/context construction; verify the exact prompt input contains it, independent of LLM guessing.
- More than five exchanges restores exactly newest five in correct order; no duplicated system message and no orphan messages.
- Mixed tool/normal exchanges restore the original tool flags. Regression: earlier tool-backed `OLD_MARKER` does not appear in a new `build_tool_prompt`, but ordinary earlier exchanges still do.
- Oversize old records are excluded by prompt budget without truncating the required new request; disabled/empty DB and corrupted DB have distinct behavior.
- Run formatting, `cargo check --all-targets`, strict Clippy and `cargo test --all-targets`. If a real daemon restart test is possible, report it separately from mock evidence.

## Stop / handoff

Commit narrowly (example `feat(memory): restore bounded working history at startup`); **do not push without authorization**. Report how startup hydration works, ordering, retention, tool-turn preservation and actual tests. Do not add inspector/delete controls or MVP 4 work yet.

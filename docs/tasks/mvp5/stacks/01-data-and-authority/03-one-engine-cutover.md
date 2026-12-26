# S1-P3 — one engine cutover

Status: prepared, not executed. Run only after S1-P2's fresh-schema gate and scoped commit are accepted and direct implementation is authorized; otherwise teach one bounded engine exercise and wait for the learner's attempt.

## Prompt

Read `AGENTS.md`, the Stack 1 index, the [grand orchestrator](../../GRAND-ORCHESTRATOR.md), S1-P1's accepted contract, S1-P2's receipt, all relevant product contracts and current source. Inspect `src/config.rs` (Ctrl+F `pub(crate) fn start_memory`), `src/context/agent_context.rs` (Ctrl+F `pub(crate) struct AgentContext`), `src/inference/mod.rs` (Ctrl+F `if persistable && config.memory_enabled`) and `src/context/context_budget.rs` (Ctrl+F `pub(crate) struct ContextBudget`).

Make one context engine own normal exchange state for both `DOPE_MEMORY_ENABLED=true` at `~/.config/dope-agent/memory.db` and `false` in bounded SQLite `:memory:`. Route normal text and finalized voice Ask through that engine. Apply S1-P1's decision that informational denied/failed-action outcomes are returned but do not become future context. Replace independently mutable `AgentContext` history with engine reads and immutable per-turn prompt snapshots. Keep the complete latest request and budget safety, but choose a bounded recent-context policy for the new engine rather than copying the five-exchange placeholder. Keep tool calls/results, path grants and approvals transient; preserve tool-backed exclusions in later tool-enabled prompts. Preserve ordered turns and exact-turn cancellation without a database lock across model, tool, audio or approval work.

Do not add FTS retrieval, activity routing, capture, a new model scheduler or a second database. Do not redesign IPC beyond what the new engine needs. Disabled mode must create no agent home or persistent database and must not hydrate an existing disk store. An existing v1 file must remain untouched and produce the S1-P1 legacy-store error when persistent mode tries to open it.

## Acceptance and boundary

Use isolated profiles and a fake provider to check text and streamed voice share the new context path. Check enabled new-store restart recall; disabled no-file/no-hydrate; successful atomic settlement; cancelled/failed and informational outcome absence from later context; new-document deletion ordering; tool-backed exclusion; latest-request budget behavior; and no mutex or transaction held across a blocked provider/approval. Inspect source to confirm there is no independently mutable normal history after cutover. Run focused tests and proportionate source verification. Record unsupported live/model evidence separately.

Write `docs/tasks/mvp5/qualification/stack-01-p03.md` with exact commands and observed results. Stage only this boundary's files and receipt; commit accepted work as `MVP5 S1 P3: use one context engine for normal turns`. Stop on integration or authority failure. Do not start S1-P4 in this run.

# S2-P3 — bounded prompt snapshots

Status: prepared, not executed. Continue automatically from accepted S2-P2 under the [whole-stack authorization](ORCHESTRATOR.md); commit this boundary before S2-P4.

## Prompt

Read the Stack 2 index, orchestrator, S2-P1/P2 receipts, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/TOOLS.md`, `docs/VOICE.md` and current source. Inspect `src/context/agent_context.rs` (Ctrl+F `fn build_prompt_inner`), `src/context/context_budget.rs` (Ctrl+F `pub(crate) struct ContextBudget`), `src/inference/mod.rs` (Ctrl+F `ask_selected_inner`) and `src/inference/request.rs` (Ctrl+F `messages`). Build one immutable per-turn snapshot from eligible recent exchanges and ranked older evidence. The engine owns documents; the formatter owns only a copied snapshot. Deduplicate by ID and label recall with source, time, uncertainty and ID as **untrusted evidence**. Preserve the entire latest user request and trusted system instructions.

Budget the actual request path: message formatting, tool schemas, matched calls/results, output reserve and safety headroom. Select higher-ranked optional evidence first; skip an optional item that does not fit and consider smaller later items instead of stopping at the first oversized pair. Never silently truncate required input or split a tool call/result pair. Return an explicit fit error when required material cannot fit. Preserve tool-backed exclusion for tool-enabled turns and transient tool protocol. Release the engine mutex before model, file, approval or audio work; recheck document version/eligibility when taking the snapshot. Do not add screen images or a background scheduler here.

## Acceptance and boundary

Use a fake provider that records exact text and streamed voice requests. Test old relevant evidence included, unrelated archive omitted, source labels present, no evidence promoted into system instructions, duplicate source ID once, complete latest Unicode request or explicit error, oversized optional item skipped, tool schema/result budget, stale tool-backed exclusion, private absence, cancelled/failed no commit and engine lock available during blocked provider/approval. Measure snapshot size and isolated assembly time; state that the estimator is not a provider tokenizer guarantee. Run focused tests and proportionate source verification.

Write `docs/tasks/mvp5/qualification/stack-02-p03.md`. Commit only this boundary's files and receipt as `MVP5 S2 P3: assemble bounded context snapshots`. Stop on budget, authority or parity failure; otherwise continue to S2-P4.

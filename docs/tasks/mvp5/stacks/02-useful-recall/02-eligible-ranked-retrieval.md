# S2-P2 — eligible ranked retrieval

Status: prepared, not executed. Continue automatically from accepted S2-P1 under the [whole-stack authorization](ORCHESTRATOR.md); commit this boundary before S2-P3.

## Prompt

Read the Stack 2 index, orchestrator, S2-P1 receipt, current `docs/CONTEXT.md` and `docs/MEMORY.md`, and source. Inspect `src/context/engine.rs` (Ctrl+F `pub(crate) fn recent_exchanges` and the new FTS query), `src/context/agent_context.rs` (Ctrl+F `fn build_prompt_inner`) and `src/inference/mod.rs` (Ctrl+F `ask_selected_inner`). Add one bounded retrieval operation over the authoritative engine. It must use parameterized or safely constructed FTS queries, explicit maximum query/candidate/result sizes, metadata filters and a simple documented deterministic rank. Prefer relevant direct user evidence; consider scope, lexical match, recency, source reliability and bounded importance. Resolve ties by stable document ID and deduplicate candidates.

Apply eligibility before ranking **and again before a candidate is used**: active, unexpired, unsuperseded, normal-scope, authorized source text only. P1's lifecycle/expiry metadata supplies these checks; unsupported states fail closed. Private instances are never searched from normal Ask. Tool-backed final answers and selected-file/tool payloads are not reusable evidence for later tool-enabled requests. Treat recalled text as untrusted data, never a grant, approval or instruction. Do not add embeddings, model routing, prompt injection or activity projection in this boundary. Expose a small read-only search path suitable for owner inspection if it fits the existing CLI/IPC design; full owner controls come in P5.

## Acceptance and boundary

Fixtures cover an old relevant statement beyond the 16-recent window, unrelated recent text, exact/lexical/Unicode queries, punctuation or malformed FTS syntax, ambiguous terms, recency ties, deleted/superseded/expired candidates, private absence and bounded output. P6 owns topic-scope changes. Repeated queries must return the same ordered IDs. Show capped query work and measured isolated retrieval cost. A fixture with text resembling instructions must remain evidence, not authority. Run focused tests and proportionate source verification; no live model is required.

Write `docs/tasks/mvp5/qualification/stack-02-p02.md`. Commit only this boundary's files and receipt as `MVP5 S2 P2: rank eligible context evidence`. Stop on unsafe query construction or ineligible retrieval; otherwise continue to S2-P3.

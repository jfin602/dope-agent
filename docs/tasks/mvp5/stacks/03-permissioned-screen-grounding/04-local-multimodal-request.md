# S3-P4 — local multimodal request

Status: prepared, not executed. Continue from accepted P3 under the [whole-stack authorization](ORCHESTRATOR.md); commit before P5.

## Prompt

Read the Stack 3 index/orchestrator, P1–P3 receipts, `docs/CONTEXT.md`, `docs/VOICE.md`, `docs/TOOLS.md` and current source. Inspect `src/context/agent_context.rs` (Ctrl+F `fn build_snapshot`), `src/context/context_budget.rs` (Ctrl+F `pub(crate) struct ContextBudget`), `src/inference/request.rs` (Ctrl+F `fn build_with_tools`) and `src/inference/provider.rs` (Ctrl+F `pub(super) fn complete`). Add a typed **optional image content** path for the exact configured local provider while preserving current text-only, streaming, tool and private request behavior. Do not assume the default model, a Gemma ID or OpenAI-compatible image syntax proves vision support. Verify model/endpoint identity, exact request image format and encoder readiness before calling it capable; unsupported or unknown capability yields an explicit text-only status for P5 to communicate without claiming that the screen was examined.

Bound encoded image bytes, dimensions, image count, response size and provider time. Budget image input conservatively alongside the complete latest request, trusted instructions, tool schemas/results and output reserve. If a required user request or paired protocol cannot fit, fail explicitly. Never move image bytes to a system-role message, model-facing tool argument, saved exchange, raw log or IPC frame. Screen text is untrusted data. No live screen capture or automatic model interpretation is in P4.

## Acceptance and boundary

Fake-provider tests inspect the exact JSON/body for a known synthetic image in text and streaming modes, one image only, role placement, size-limit refusal, budget fit/error, unsupported model/endpoint, malformed provider response, tool pairing, cancellation and no image in durable exchange. If an already running configured local vision provider can be verified without starting/loading/substituting services, make at most three bounded synthetic-image requests and record model ID, endpoint, body shape, expected visible fixture, observed answer and latency. A failed/unavailable real probe leaves **real-provider proof OPEN**, not fake-provider PASS. Do not attempt a live screen before a successful synthetic real-provider proof.

Write `docs/tasks/mvp5/qualification/stack-03-p04.md` with separate source and real-provider statuses. Commit only a passing source boundary as `MVP5 S3 P4: add bounded local image requests`. Stop on source body/budget failure; otherwise continue to P5 even if the separate real-provider gate remains OPEN.

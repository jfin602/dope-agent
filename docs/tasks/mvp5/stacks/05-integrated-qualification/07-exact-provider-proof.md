# S5-P7 — exact local image-provider proof

Status: prepared, not executed. Continue under the [whole-stack authorization](ORCHESTRATOR.md); commit the evidence before P8.

## Prompt

Read P1–P6, Stack 3 P4 and Stack 4 P6/P8 receipts, `docs/CONTEXT.md` and `docs/CONFIG.md`. Inspect `src/inference/image.rs` (Ctrl+F `pub(super) fn complete_verified`) and `src/inference/observation_worker.rs` (Ctrl+F `pub(crate) fn run_next`). Read the configured endpoint/model identity without logging credentials. Query only the already-running local provider's bounded model list. If the exact configured ID is absent, do not load, substitute or probe another model; record OPEN with the observed identity mismatch and text-only fallback. If present and authorized, run the existing two bounded synthetic-color image probes, then a controlled synthetic test of the coarse observation request and a simple screen-grounding question. Do not use a real screen in P7.

## Acceptance and boundary

Record exact configured/advertised model IDs, endpoint class, image format, proof response, token/context behavior, timeouts and failure/unsupported behavior without private prompts. A completed image proof must actually show the model processed image content; an HTTP success alone is insufficient. Check proof-cache invalidation on model/endpoint change and interactive admission between probes. A read-only subagent reviews identity and evidence interpretation. Write `docs/tasks/mvp5/qualification/stack-05-p07.md`; commit as `MVP5 S5 P7: qualify exact local image provider`. If unavailable, mark OPEN and hold P8's visual tests; continue only independent P9 inventory and P10 PARTIAL handoff. A provider proof is not native screen acceptance.

# S4-P6 — bounded observation worker

Status: prepared, not executed. Continue from accepted P5 under the [whole-stack authorization](ORCHESTRATOR.md); commit before P7.

## Prompt

Read the Stack 4 index/orchestrator, P1–P5 receipts, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/TOOLS.md` and source. Inspect the P1 coordinator, P2 event intake, `src/observation.rs` (Ctrl+F `pub(crate) fn validate`), `src/inference/image.rs` (Ctrl+F `pub(super) fn complete_verified`) and `src/context/engine.rs` (Ctrl+F the P4 candidate insert). Admit at most one coalesced permitted event as a bounded, lower-priority model work unit through the **same configured reasoning model**. The observation request carries no model-facing action tools and no power to approve storage. Request a compact structured proposal; parse it as untrusted data and validate allowed fields, UTF-8 length, source metadata, uncertainty, scope and provider identity in Rust.

Only after P3/P5 gates pass may a minimized proposal commit to the same engine. Recheck capture and storage grants, restart-distinct identities/epochs, current scope/target, frame age, validated root capture metadata, cancellation and interactive priority immediately before commit. Persist no raw frame, raw OCR transcript, tool payload or screen-intent Q/A. A visual model claim is uncertain inference, not a user-stated fact or verified observation. If any check fails, discard the proposal; never retry an uncertain write or use a stale response. A provider call already transmitted cannot be recalled, and unsupported backend cancellation leaves an explicit settling state. Cache exact-provider synthetic-image proof only within a bounded, explicitly invalidated model/endpoint identity; cap probe retries under event load. No maintenance summary is in P6.

## Acceptance and boundary

Fake event/capture/provider tests cover exact tool-free body and owner-acknowledged sending-image status, malformed/oversized JSON, hallucinated fields, prompt-injection-looking screen content, provider timeout/partial response, duplicate event, interactive arrival, revoke before send/after send, scope switch, expiry, correction/forget during inference, failed transaction and restart. Show no writes when persistence or separate consent is off, and no screen-derived recall after revoke or restart even if retained records are owner-visible; only P5 explicit selected reuse can restore eligible prior uncertain records. Verify bounded probe frequency and invalidation on model/endpoint change. Measure fixture queue, frame age, provider work and Ask waiting time. Real configured image capability and native capture remain separate OPEN gates unless directly proven.

Write `docs/tasks/mvp5/qualification/stack-04-p06.md`. Commit only this boundary as `MVP5 S4 P6: validate consented observations`. Stop on unsafe model authority or stale commit; otherwise continue to P7.

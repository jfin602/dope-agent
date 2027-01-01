# 02 — Stream safe activity into Working

## Outcome and Rust concept

The open Working section receives bounded, ordered summaries of observed turn stages and validated tool actions. It distinguishes proposal, approval request, denial, execution and result. It never renders model reasoning or raw tool protocol. This teaches typed events and the difference between a model proposal and an authorized side effect.

## Read set and implementation boundary

Require accepted [01](01-turn-shell.md). Read [TOOLS.md](../../TOOLS.md), `src/protocol.rs` (Ctrl+F `pub enum StreamEvent`), `src/inference/mod.rs` (Ctrl+F `run_agent_with_status`), `src/ipc.rs` (Ctrl+F `fn stream_event` and `request_stream_with_provisional`) and `src/desktop/mod.rs` (Ctrl+F `request_stream_with_provisional`). Add a small display-safe event vocabulary for observed stages and tool actions; derive tool labels from checked calls and outcomes from actual results, never from raw arguments or provider text. Reuse exact turn and ordered stream IDs, frame bounds, serialized writes, cancellation and UI generation checks. Bound the number and length of RAM entries. Show a neutral processing state when there is no safe event; a proposed call is never marked executed. Feed events into 01's disclosure without putting them in context-engine documents, prompt history, logs or Markdown exports. Keep provisional/model `reasoning_content` out of Working and speech.

## Checks and gate

Exercise the real stream path with disposable fake-provider turns and malformed IPC fixtures for fragmented and duplicate/out-of-order events, validated read/inspect/open/write, rejected calls, approval granted/denied/timed out, tool error, cancellation and chat/brain switch. Assert exact included/excluded activity, no args/results/secrets, no cross-turn display, and unchanged final answer and export bytes. A tool-bearing turn may deliver its answer only after tool work; do not claim every answer has live token deltas. Record evidence in `qualification/02-safe-activity.md` and commit a passing boundary as `transcript 02: stream safe turn activity`.

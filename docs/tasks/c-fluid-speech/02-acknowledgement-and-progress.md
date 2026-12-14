# F2 — Immediate acknowledgement and verified progress

Status: **WAITING — implementation prompt only**. Requires an F1 receipt and passing gate. Read [stack rules](README.md), `AGENTS.md`, `docs/PRINCIPLES.md`, `docs/VOICE.md`, the F1 receipt, current source and git status. Implement **only F2**, write `qualification/F2-acknowledgement-and-progress.md`, then stop. Do not start F3.

## Task

After a desktop Ask is admitted, show an immediate temporary acknowledgement such as “Got it. I’m working on that.” while the daemon continues the **same** request. For voice Ask, use the existing selected local synthesis/playback path to speak a short acknowledgement when available; start model work without waiting for that audio. If synthesis fails or the model finishes first, keep the visible answer/error responsive and do not delay the final reply for the cue. Text Ask needs the visible acknowledgement, not TTS. The acknowledgement is presentation state, not model output, an assistant history message, a second LLM call, or proof that any tool ran.

Show only verified later states: model waiting/generating, actual tool execution, exact-action approval, finalizing, cancellation/uncertain settlement, completed answer, or error. Do not expose reasoning or use “reading/opening” before a validated tool call. Keep the acknowledgement distinct from provisional answer text and the canonical final answer. Clear or replace it on terminal success/failure; on cancellation stop its owned playback and reject late UI/audio events by turn identity. Preserve the existing two-phrase answer queue, speech serialization, one-Ask behavior and text path.

Starting points: `src/desktop/mod.rs` (Ctrl+F `set_inference_state("processing"`), `ui/assistant.slint` (Ctrl+F `Thinking...`), `src/ipc.rs` (Ctrl+F `fn stream_ask`), `src/protocol.rs` (Ctrl+F `enum StreamEvent`), and current speech worker code. Add typed progress IPC only if the client cannot otherwise distinguish real daemon states; keep frames bounded and legacy clients compatible.

## Gate

Focused tests for prompt acknowledgement before provider output, voice TTS failure/final-answer race, quick completion, `length` error, approval, cancellation and stale turns. Assert exactly one canonical final/error and no saved acknowledgement. Run format check, `cargo check --all-targets`, targeted tests and `make verify` when safe. A synthetic speaker/TTS fixture can prove ordering and cleanup, not audible hardware timing. Do not activate the owner's microphone or speakers or restart the installed service. Record evidence tiers separately.

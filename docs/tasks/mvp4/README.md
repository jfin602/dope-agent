# MVP 4 — voice experience prompt stack

Status: WAITING; documentation only, 2026-12-12. Baseline MVP 3 basic persistence is qualified; prior installed/native/live gaps remain. Read [product principles](../../PRINCIPLES.md), [voice contract](../../VOICE.md) and [configuration](../../CONFIG.md). These seven prompts group the 12 planned learner lessons for individually authorized Codex implementation. Run in order, one per invocation, review receipt before proceeding. Do not execute this stack merely because it exists. A blocked runtime gate must be resolved before dependent live qualification; mock-only work never counts as live acceptance.

| Prompt | Lessons | Gate |
| --- | --- | --- |
| [P1 — Verify existing speech runtimes and configure voice](01-runtime-and-config.md) | 4.1 | Runtime API/identity and config |
| [P2 — State machine, microphone and local STT](02-capture-and-transcription.md) | 4.2–4.4 | Explicit capture and final transcript |
| [P3 — Pocket TTS and complete spoken interaction](03-spoken-vertical-slice.md) | 4.5–4.6 | Complete real spoken slice |
| [P4 — Streaming provider, IPC and answer-only phrases](04-streaming-and-phrases.md) | 4.7–4.8 | Bounded streaming and classified phrases |
| [P5 — Exact-turn interruption, cancellation and recovery](05-interruption-and-settlement.md) | 4.9 | Exact cancellation and settlement |
| [P6 — Desktop hotkey and runtime efficiency](06-hotkey-and-runtime-lifecycle.md) | 4.10–4.11 | Native hotkey and resource lifecycle |
| [P7 — Full voice experience qualification](07-live-qualification.md) | 4.12 | Live acceptance and measured usefulness |

Qualification receipts belong under qualification/ as tasks run; preserve failure evidence. No automatic deployment, push, milestone advancement or subsequent prompt execution. The next manual course checkpoint remains MVP 4.1.

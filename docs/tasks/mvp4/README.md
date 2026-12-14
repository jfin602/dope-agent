# MVP 4 — voice experience prompt stack

Status: P1 PASS; P2 and P3 PASS by owner acceptance; P4 and P5 PASS on isolated source-built live checks; P6 has a [qualification receipt](qualification/P6-hotkey-and-runtime-lifecycle.md); P7 **FAIL at its first native spoken-turn gate**, 2026-12-13. P4 played a classified prose phrase before LM Studio finished generating; it required an explicit reasoning override for the loaded Gemma 4 model. P5 confirmed exact-turn daemon settlement and prompt native playback stop; earlier failures and unverified backend termination remain in the receipts. Baseline MVP 3 basic persistence is qualified; prior installed/native/live gaps remain. Read [product principles](../../PRINCIPLES.md), [voice contract](../../VOICE.md), [configuration](../../CONFIG.md), and the [orchestration progress log](qualification/orchestration-progress.md). The owner explicitly authorized sequential execution and boundary commits for that run. A blocked gate stops progression; mock-only work never counts as live acceptance.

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

The owner later selected a [bundled Balanced voice distribution follow-up](bundled-balanced-voice.md). It is a documentation decision and a new implementation/qualification gate, not a retroactive edit to P1–P7 or authorization to execute another prompt. P7's failed native attempt remains failed until rerun with evidence.

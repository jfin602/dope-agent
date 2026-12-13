# MVP 4 orchestration progress

Execution authorization: owner-provided MVP 4 orchestrator, 2026-12-12. Commit each successful prompt boundary, then continue in order. No remote push or installed service change is authorized. The owner separately consented to bounded synthetic speech probes, an isolated Voice Lab process, and isolated microphone/speaker tests.

| Prompt | Status | Starting commit | Resulting commit | Verification / receipt | Remaining limitations |
| --- | --- | --- | --- | --- | --- |
| P1 runtime/config | PASS | `c90ce8569aed1f7af112805c182ba894ae42fffa` | `73555c2986a6aafe20f8f0ba1ea1c1da5b404f5d` | `make verify` 93/93; isolated live STT/TTS fixture and Rust adapter probe; [receipt](P1-runtime-and-config.md) | No mic/speaker; shared TTS WAV slot; no request-scoped streaming |
| P2 capture/STT | PASS (owner acceptance) | `73555c2986a6aafe20f8f0ba1ea1c1da5b404f5d` | `ee6375436ce587878935c4212f156506182fda27` | `make verify` 96/96; native hold/release and monitor-input phrase preview PASS; earlier physical microphone phrase returned empty final; [receipt](P2-capture-and-transcription.md) | Owner-reported gate acceptance; physical microphone reliability remains for P7 |
| P3 spoken slice | PASS (owner acceptance) | `ee6375436ce587878935c4212f156506182fda27` | `88ff0d7cfa3f5fd947222055bb94ee6854184e58` | `make verify` 98/98; isolated monitor-input voice→Gemma→Pocket first turn and follow-up; text continuity and approval CLI regression; owner-reported physical mic, audible answer and spoken follow-up; [receipt](P3-spoken-vertical-slice.md) | Playback-stop attempt inconclusive; P5 must qualify stop |
| P4 streaming/phrases | PASS (isolated live) | `88ff0d7cfa3f5fd947222055bb94ee6854184e58` | `72f87670398fe435a0adfaa3a60e80f3affe499a` | `make verify` 110/110; real LM Studio SSE and source-built native prose playback began 1.72 s before successful model terminal; [receipt](P4-streaming-and-phrases.md) | Requires explicit Gemma reasoning override; P7 latency targets not met; exact-turn cancellation is P5 |
| P5 interruption/settlement | PASS (isolated live) | `72f87670398fe435a0adfaa3a60e80f3affe499a` | Pending boundary commit | `make verify` 115/115; exact cancellation/status and next live Gemma turn; native generation and playback stops, 10–26 ms audio process exits; [receipt](P5-interruption-and-settlement.md) | Backend termination after transport abort unverified; P7 repeated timing/accuracy remains |
| P6 hotkey/lifecycle | WAITING | — | — | — | Native shortcut and devices unverified |
| P7 live qualification | WAITING | — | — | — | All full-product targets unmeasured |

The P1 result SHA was written after the P1 commit and included in the P2 boundary commit. The P2 result SHA was included in the P3 boundary commit; the P3 result SHA is recorded in P4, and the P4 result SHA in the P5 working tree. Owner acceptance after the earlier P2 failure permits P3 progression without changing the original test evidence.

# C3 — managed Moonshine STT qualification

**Status: PARTIAL at source and isolated native tiers (2026-12-13).** The pinned adapter, private IPC, prerecorded fixture, repeated requests, model-file failures, silence rejection, and an isolated monitor capture passed. A 35-second client timeout is configured but a stuck native call was not induced or recovered; native in-flight cancellation suppresses the reply but does not interrupt computation. The original P7 full spoken-turn failure remains unchanged and the installed app was not qualified. Stop at C3; C4 is not authorized by this receipt.

## Prerequisites and source identity

- C1's completion addendum records **PASS** for the staged native Moonshine fixture, exact assets, and pinned notice inventory. C2 records **PASS at source/mock tier** for same-user binary speech IPC. C2's older statement that C1 notices were blocked predates C1's completion addendum; neither receipt is rewritten here.
- Base and final Git HEAD: `8360cf0f1c8717083b0cd4d30159fd658a18b490` on `main`. The working tree was clean before C3. No commit, push, install, service replacement, owner config edit, model download, or persistent memory change occurred.
- C3 changed `src/moonshine.rs`, `src/{main,voice,speech_ipc,ipc,config}.rs`, `docs/{VOICE,CONFIG}.md`, and this receipt. The staged C1 files under `/tmp/dope-c1.HbzEzm/stage` were read, not changed. A 411 MB task-owned `/tmp/dope-c3.izx17J` test package/profile was removed after its isolated daemon stopped.

## Implemented boundary

`DOPE_STT_PROVIDER=moonshine-native` explicitly selects the native STT adapter; the existing `voice-lab` selection remains the default. The daemon resolves a package root above `bin/dope-agent`, checks SHA-256 and byte count for the eight C1-pinned Small Streaming model files plus `libmoonshine.so` and its ONNX library, rejects missing/non-regular/mismatched files, checks C API `30000`, then loads architecture `SMALL_STREAMING` (4) with `ort_providers=CPU`. A `SpeechShared` mutex retains the transcriber for the selected daemon profile and serializes requests. Status reports verified **STT** readiness or a specific failure; generic loaded/reachable fields and TTS/device readiness remain unverified. This is CPU provider selection and native acceptance, not independent instruction-level placement measurement.

The daemon receives one bounded completed WAV over C2 same-user IPC. It validates mono 16 kHz PCM16 and at most 30 seconds, converts samples in memory, rejects empty/malformed/silent or near-silent input, reads complete text from the pinned C transcript structure, and rejects empty/invalid/oversized results. The Slint client's capture and speaker ownership are unchanged. A failed transcription returns a keyed speech error; the existing desktop path invokes Ask only for `Ok(text)`. The client read limit for transcription is 35 seconds; C2 cancellation still rejects stale results. The existing external Voice Lab TTS path and its explicit configuration remain unchanged. No Python runtime, public speech port, new model, or raw-audio file was added.

## Evidence

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check`; `cargo check --all-targets` | PASS at final source. An intermediate format check failed on two formatting-only hunks; `cargo fmt --all` corrected them. |
| `make verify` | Final PASS: format, all-target check, strict Clippy, and all-target tests; **130 passed, 0 failed, 3 ignored** in the main target. Seven example targets had zero tests. An earlier run stopped at Clippy's `chunks_exact` and `% 2` style lints; those were corrected before the final pass. |
| Focused staged tests with `DOPE_C3_TEST_STAGE=/tmp/dope-c1.HbzEzm/stage` and `--ignored --nocapture` | Native prerecorded `two_cities_16k.wav` transcribed twice through one `Moonshine` handle with matching final text; silent PCM was rejected. A missing `adapter.ort` and same-size changed `adapter.ort` were rejected before load. A corrupt ONNX library was rejected. These are staged native tests, not installed-app evidence. |
| Isolated daemon with temporary HOME/runtime and a source-built binary placed under a test package `bin/` | `voice status` reported managed STT ready after pinned-file checks and C API load. Two private Unix-socket WAV requests, IDs 401 and 402, returned the same final transcript: “It was the best of times, it was the worst of times. It was the age of wisdom, It was the age of forty.” Source retains one handle after first load; no per-turn reload branch exists. No Voice Lab process was started or contacted for STT. |
| Private IPC cancellation | Cancel-before-request ID 403 and cancel-during-request ID 404 each returned `speech_error` with the matching transcription ID and “Speech request cancelled”; no transcript response followed. The cancellation flag suppresses output but cannot preempt a native C call already running. The 35-second client timeout was source-checked, not exercised against a hung native call. |
| `git diff --check` | PASS. |

### Native capture, separate from direct-fixture accuracy

The supported PipeWire default sink was `alsa_output.pci-0000_c1_00.5-platform-amd_sdw.HiFi__hw_amdsoundwire_2__sink`; the selected source was its `.monitor` (source index 58). During playback, `pactl list short` showed a sink input and a source output both attached to index 58 at mono 16 kHz. A pipe-only observation captured 320,000 PCM bytes in about 10 seconds while the eight-second fixture played, with peak level **-18.62 dBFS** and RMS **-41.63 dBFS**. No PCM file was written.

The focused native `Capture::start` test then used that monitor and sink with the same C1 `two_cities_16k.wav` fixture. It returned **256,000 PCM bytes (8.0 seconds)**, peak absolute PCM16 sample **4,043**, and the native final text: “It was the best of times, it was the worst of times. It was the age of wisdom, It was the age of four.” That differs at the final word from direct-fixture “forty”; it is a successful nonempty monitor capture, not an exact-match accuracy pass. The original P7 Pocket question fixture and its 5.5-second Slint hold were not reproduced. No capture/routing defect was demonstrated, so `src/voice_capture.rs` was not changed. The [P7 FAIL receipt](../../mvp4/qualification/P7-full-voice-experience.md) remains intact.

The isolated agent home contained only its 308-byte `config.env`; the runtime directory contained a socket and lock. Capture, PCM conversion, and speech IPC kept audio in memory. This bounded inventory does not prove absence of all possible host artifacts. The task-owned daemon exited normally, and its temporary profile/package was removed. The installed user service and config were untouched.

## Remaining gate

An actual native-call hang, timeout recovery, and computation-level cancellation were not demonstrated. The in-process transcriber may remain busy after a timed-out client request; that needs worker lifecycle/recovery qualification before a PASS. The P7-style Slint spoken turn, physical microphone reliability, Pocket synthesis, clean installation, and full end-to-end voice experience remain separate later gates. No P7 or installed GREEN claim is made.

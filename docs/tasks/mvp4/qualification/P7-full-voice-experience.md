# P7 qualification — full voice experience

Disposition: **FAIL at the first native spoken-turn gate**, 2026-12-13. Source checks and selected isolated live checks passed, but the first speaker-monitor utterance produced an empty final transcript and no Ask. Full P7 is not green. Base and final **source** identity: `1f11b65bc8d61a0b1700d4cf7288fd6add505db7` on `main`. The working tree was clean before P7; P7 changed documentation only. No source implementation, installed executable, private config, owner model selection, or installed service was changed.

## Earlier evidence and authorization

The current guidance, source and P1–P6 receipts were reviewed. Those receipts preserve isolated source-built passes, selected live behavior and owner-reported physical voice use. P4's single warm native run started playback about 3.86 s after release and 1.56 s after first classified answer content, above the proposed 3 s and 300 ms goals. P6 has individual resource and hotkey samples, not a distribution. Neither is relabeled as P7 evidence.

The owner first authorized use of already-running local services, microphone, speakers and Cinnamon in an isolated profile. Voice Lab was initially absent: `ss -ltnp` showed no 8765 listener; `curl --silent --show-error --max-time 3 http://127.0.0.1:8765/api/status` failed with exit 7. P7 was recorded as BLOCKED. The owner then authorized starting what was needed to continue. Only a task-owned Voice Lab process was started; the installed agent and LM Studio were left running.

## Source and runtime identity

| Command | Result |
| --- | --- |
| `git status --short --branch`; `git rev-parse HEAD`; `df -h .` | Clean `main`, seven commits ahead of origin; HEAD above; 6.6 GiB free before checks. |
| `cargo fmt --all -- --check` | PASS, exit 0. |
| `make verify` | PASS, exit 0: formatting, `cargo check --all-targets`, strict `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`; **117 passed, 0 failed, 0 ignored** in the main target. Seven example targets had zero tests each. Legacy text/IPC, Slint state, safe tools, voice and SQLite tests were included. This is source/mock evidence. |
| `cargo build --bin dope-agent` | PASS, exit 0; this source-built binary was used for isolated checks. |
| `scripts/run.sh` from `/home/jfin/dev/llm-zone/voice-lab` | Started only task-owned Voice Lab on `127.0.0.1:8765`; the script sets an offline model cache and clears CUDA visibility. |
| `curl --silent --show-error --max-time 120 -X POST http://127.0.0.1:8765/api/load -H 'Content-Type: application/json' -d '{"config":"balanced"}'` | HTTP success: `Moonshine English Small Streaming`, `kyutai/pocket-tts`, variant `english_18m_2026-10`, voices `alba`/`anna`, speed unsupported; reported load 7.045 s. |
| `curl --silent --show-error --max-time 5 http://127.0.0.1:1234/v1/models` | LM Studio listed `google/gemma-4-26b-a4b-qat` among other IDs. The isolated config selected that ID and `/v1/chat/completions`; the observed llama-server used its Gemma QAT model file. No per-response provider model attestation was captured. |

The temporary profile was `/tmp/dope-agent-p7-5oBl7W`, with separate HOME and runtime directory. Its config selected Gemma, reasoning effort `none`, output budget 800, opt-in memory, exact Moonshine/Pocket routes, `alba`, and push-to-talk. On first start, Rust rejected the temporary `.config` parent because it was accidentally created group-writable (775). After correcting only those test-directory modes to 0700, the daemon started. Config and database were 0600; agent home and runtime were 0700. This was fixture setup, not a product code change.

## Isolated live CLI and memory results

| Check | Observed result |
| --- | --- |
| `dope-agent ping` and `voice status` under temporary HOME/runtime | `pong`; status showed configured routes and explicitly said loaded identities/devices were unverified by that command. |
| `ffmpeg` trim/resample of Voice Lab `fixtures/two_cities.wav` to 8 s mono 16 kHz PCM16; `dope-agent voice probe /tmp/dope-agent-p7-5oBl7W/two_cities_16k.wav` | PASS: “It was the best of times, it was the worst of times. It was the age of wisdom, It was the age of foolishness.” Pocket returned 122,924 bytes of validated WAV. Probe opened no microphone/speaker and saved no generated audio. An initial untrimmed 44 s resample exceeded the fixture limit and was replaced before probing. |
| Live text Ask to remember `lantern` and reply `READY`; next Ask for the word | `READY`, then `lantern`, both exit 0. CLI wall times 2.69 s and 3.66 s, not voice-stage latencies. |
| Terminate and restart only the isolated daemon; Ask for the pre-restart word | `lantern`, exit 0, 7.47 s wall; private SQLite list showed saved exchanges. This is one live-model restart recall, not sustained reliability or installed-service evidence. |
| Selected temporary file containing bird `Mallow`; `ask --file ...` | `Mallow`, exit 0, 9.87 s. Grounded in an authorized current-turn read. |
| Selected temporary output file; reply `n` to exact write approval | Proposed `P7 DENIED`; response reported denial, file stayed zero bytes, no completed denied turn appeared in `memory list`. |
| Same selected output; reply `y` | Proposed `P7 APPROVED`; verified action wrote 11 bytes, file content was exactly `P7 APPROVED`, and the completed tool-backed turn appeared in `memory list`. |

These checks used the existing text CLI, live local Gemma route, same-user IPC and opt-in SQLite. They do not prove voice/text alternation through the native desktop. The agent did not silently substitute a model or endpoint.

Representative exact CLI invocations (all with the same temporary profile) were:

~~~sh
env HOME=/tmp/dope-agent-p7-5oBl7W/home XDG_RUNTIME_DIR=/tmp/dope-agent-p7-5oBl7W/runtime target/debug/dope-agent voice probe /tmp/dope-agent-p7-5oBl7W/two_cities_16k.wav
env HOME=/tmp/dope-agent-p7-5oBl7W/home XDG_RUNTIME_DIR=/tmp/dope-agent-p7-5oBl7W/runtime timeout 90 target/debug/dope-agent ask 'For this test, remember the word lantern. Reply with exactly READY.'
env HOME=/tmp/dope-agent-p7-5oBl7W/home XDG_RUNTIME_DIR=/tmp/dope-agent-p7-5oBl7W/runtime timeout 90 target/debug/dope-agent ask 'What test word did I ask you to remember? Reply with the word only.'
env HOME=/tmp/dope-agent-p7-5oBl7W/home XDG_RUNTIME_DIR=/tmp/dope-agent-p7-5oBl7W/runtime timeout 90 target/debug/dope-agent ask 'Before this daemon restart, what word did I ask you to remember? Reply with that word only.'
env HOME=/tmp/dope-agent-p7-5oBl7W/home XDG_RUNTIME_DIR=/tmp/dope-agent-p7-5oBl7W/runtime timeout 90 target/debug/dope-agent ask --file /tmp/dope-agent-p7-5oBl7W/fact.txt 'Read the selected file. What is the bird named? Answer with the name only.'
printf 'n\n' | env HOME=/tmp/dope-agent-p7-5oBl7W/home XDG_RUNTIME_DIR=/tmp/dope-agent-p7-5oBl7W/runtime timeout 90 target/debug/dope-agent ask --output /tmp/dope-agent-p7-5oBl7W/action-note.txt 'Write exactly P7 DENIED to the selected output file. If permission is denied, say so.'
printf 'y\n' | env HOME=/tmp/dope-agent-p7-5oBl7W/home XDG_RUNTIME_DIR=/tmp/dope-agent-p7-5oBl7W/runtime timeout 90 target/debug/dope-agent ask --output /tmp/dope-agent-p7-5oBl7W/action-note.txt 'Write exactly P7 APPROVED to the selected output file. Report the outcome briefly.'
~~~

## Native Cinnamon/X11 and failed spoken turn

- The source-built Slint desktop ran with the temporary HOME/runtime, existing Pulse socket, X11 display and authority, and debug stage logging. The installed daemon/desktop kept their separate sockets. A task-owned XTest helper clicked the visible window. `xprop` showed Pin added `_NET_WM_STATE_ABOVE`, Sticky added `_NET_WM_STATE_STICKY` independently, and turning Pin off left Sticky set. `wmctrl -s 1` switched to Workspace 2; `xwininfo` still showed the window `IsViewable`. Workspace 1 was restored. This is source-built native evidence, not installed shortcut acceptance.
- With the default physical microphone selected, a four-second held voice control opened `/usr/bin/parec` at 16 kHz mono and one PipeWire source output. Both closed after release. No one spoke; Moonshine returned an invalid/empty final transcript in 246 ms and no Ask was submitted. This checks capture lifecycle, not recognition accuracy.
- Only the temporary config was changed to the default speaker sink's monitor source; only the task-owned desktop restarted. A Pocket-generated fixture saying “What is two plus two? Answer in one short sentence.” was 3.28 s and 157,484 bytes. Pocket's direct response reported first playable audio at 0.476 s; this is synthesis-service timing, not agent playback timing. The fixture was played with `ffmpeg ... | pacat --playback --raw --rate=24000 --format=s16le --channels=1` during a 5.5-second XTest hold. `pacat` exited 0 after 3.27 s.
- **Material failure:** the recorder finalized at `17:15:29.806 UTC`; `/api/transcribe` returned HTTP 200, and Moonshine settled in 60 ms with an empty final transcript. The window showed `Voice transcription failed: Invalid or empty final transcript`. No Ask or persisted voice exchange followed. The direct prerecorded-fixture STT probe had passed. The monitor name matched the observed default sink, but sink-input/source-output overlap and captured PCM level were not measured during this attempt. Cause unproven; this is no STT accuracy or end-to-end voice pass.
- The stimulus playback command was `ffmpeg -nostdin -loglevel error -i /tmp/dope-agent-p7-5oBl7W/question.wav -f s16le -ac 1 -ar 24000 - | pacat --playback --raw --rate=24000 --format=s16le --channels=1 --client-name=dope-agent-p7-fixture`. A task-owned XTest helper held the voice control at screen coordinates (380, 1166) for 5.5 seconds; that helper and fixture were temporary and are no longer present.
- Following the stop-at-first-material-failure rule, there was **no second native spoken attempt, repair, or broader P7 run**. The task-owned desktop, daemon and Voice Lab were stopped. LM Studio and the owner's installed agent processes remained running. `memory list` after failure showed no new voice exchange. After recording the evidence, the task-owned temporary profile and WAV fixtures were removed with a checked path/ownership guard.

Rust's `Capture` owns the recorder child and its reader thread; stopping or dropping that value closes both resources. `VoiceState` tracks an utterance generation so a late result cannot become a newer turn. These boundaries explain the observed cleanup and no-Ask result, while leaving the actual audio-routing cause open. The tradeoff is that final-only STT cannot recover a missing or silent capture without another explicit utterance.

One process snapshot before shutdown showed isolated daemon 22,172 KiB RSS, desktop 170,652 KiB RSS, Voice Lab parent 30,596 KiB RSS and loaded worker 757,124 KiB RSS. `ps %CPU` values (0.1%, 1.4%, 0.6%, 20.5%) were process-lifetime averages, **not** idle or active CPU intervals. The agent home contained only `config.env` and `memory.db`; no application WAV or logs directory appeared. This narrow inventory does not prove absence of every possible remnant. WAVs outside the agent home were explicit temporary fixtures.

## P7 boundary and next action

Successful P7 end-to-end spoken-turn samples: **0**. Native monitor attempts: **1 failed**; silent physical-microphone capture: **1**, not an accuracy fixture. Service load: **1**; direct STT/TTS probe: **1**. No five-cold/five-warm distribution, median or p95 exists. Hotkey-to-listening, release-to-final-transcript, first-audio and release-to-audio targets cannot be evaluated from a failed turn. P4's earlier single warm playback sample missed its release-to-audio and phrase-to-audio goals; it remains earlier evidence, not a P7 aggregate.

Unrun after the failure: fixed **native** utterance accuracy and grounded answers; text→voice→text and spoken two-turn continuity; voice tool approvals/denials; capture/transcription/inference/playback/approval interruption; verified provider settlement and repeated spoken requests; speech service/device/model loss and recovery; actual Cinnamon shortcut and optional voice hotkey in this build; long structured answers; sustained privacy, idle/active resource and cold/warm timing checks. Installed-build acceptance is separate and was not authorized or performed. The course checkpoint and MVP 5.1 do not advance.

Next: in a separately authorized diagnostic run, observe the exact Pulse sink input and monitor source output **while** the fixture plays, plus privacy-safe captured byte count/level and duration before STT. Reproduce once with synchronized timing; if a narrow MVP 4 defect is confirmed, fix it with a focused test and rerun the failed gate before continuing P7. Preserve this failed attempt in the record.

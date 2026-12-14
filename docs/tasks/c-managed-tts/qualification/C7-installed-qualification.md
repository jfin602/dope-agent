# C7 — installed managed-voice qualification

**Overall: FAIL at the physical microphone-to-speaker gate (2026-12-14).** The source gate, offline installed speech startup, private speaker-monitor route, five warm monitor turns, and selected live reasoning/tool checks passed. The first installed **physical microphone** UI turn added words absent from the known utterance, produced a long unrelated continuation, and produced no speech output. C7 stopped at that material failure. The original [P7 FAIL](../../mvp4/qualification/P7-full-voice-experience.md) and C3 PARTIAL receipts remain unchanged; this receipt does not mark MVP 4 or the learner checkpoint complete.

## Scope and identity

- Base and final source HEAD: `be28b50d47b3a847b1526cb4387973b73793da50` on `main`. The working tree was clean before C7. This receipt is the only repository change. No code change was justified: the previously failed monitor route was nonempty here, and a narrow capture defect was not confirmed. No commit, push, course change, owner-profile install, owner config edit, or owner-service restart occurred. The owner's `dope-agent` user service was active at PID **1470** before and after the run.
- C1's completion addendum is PASS for the pinned staged assets/notices; C2 is source/mock PASS; C3 retains its historical PARTIAL timeout/capture result; C4 and C5 passed their stated native tiers; C6 passed its isolated offline install gate. C5 later demonstrated worker timeout recovery, but it did not rewrite C3. The original P7 speaker-monitor failure remains historical evidence.
- Host: Linux Mint 22.3, Cinnamon/X11, x86_64, PipeWire PulseAudio compatibility server. The installed test profile was a fresh private `HOME=/tmp/dope-c7.nFkR7r/home` and `XDG_RUNTIME_DIR=/tmp/dope-c7.nFkR7r/runtime` on the existing X11 session, **not** a separate login account or the owner's installed profile. The test used no Voice Lab process, Python environment, speech cache, HF token, model download, or separately started speech server. Python and ffmpeg on the **test host** created bounded synthetic fixtures and measured transient PCM; neither is a target-machine runtime dependency.

## Source gate

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | PASS, exit 0. |
| `cargo check --all-targets` | PASS, exit 0. |
| Focused `cargo test --all-targets` filters for IPC, Slint/Settings, memory, capture, playback, phrase handling, and speech lifecycle | **44 passed, 0 failed, 1 ignored** across eight filters. The ignored native Pocket IPC test requires its separately staged fixture. |
| `make verify` | PASS, exit 0: format, all-target check, strict Clippy, and all-target tests. Main target: **136 passed, 0 failed, 5 ignored**; seven example targets: zero tests each. |

This is source/mock evidence. The five ignored tests include native fixtures requiring a staged package or isolated monitor setup; their earlier C receipts remain the evidence for those runs.

## Archive installation and identity

The tested archive was `target/offline/dope-agent-0.1.0-mint-x86_64.tar.gz`, **261,990,779 bytes**, SHA-256 `cb716ff79744c21c0d28c085493cf056d5f32b068ae54965c0a7e62a64180b09`, version `0.1.0-a4bc9ce839e3`. The exact installation commands were:

```sh
mktemp -d /tmp/dope-c7.XXXXXX  # returned /tmp/dope-c7.nFkR7r
mkdir -m 700 -p /tmp/dope-c7.nFkR7r/home /tmp/dope-c7.nFkR7r/runtime /tmp/dope-c7.nFkR7r/empty-hf /tmp/dope-c7.nFkR7r/archive
tar -xzf target/offline/dope-agent-0.1.0-mint-x86_64.tar.gz -C /tmp/dope-c7.nFkR7r/archive
bwrap --unshare-net --ro-bind / / --dev-bind /dev /dev \
  --bind /tmp/dope-c7.nFkR7r /tmp/dope-c7.nFkR7r \
  --setenv HOME /tmp/dope-c7.nFkR7r/home \
  --setenv XDG_RUNTIME_DIR /tmp/dope-c7.nFkR7r/runtime \
  --setenv HF_HOME /tmp/dope-c7.nFkR7r/empty-hf \
  --setenv HF_HUB_OFFLINE 1 -- \
  /bin/sh /tmp/dope-c7.nFkR7r/archive/install.sh
```

The installer exited 0. Installed version disk use was **378,466,476 bytes**. `sha256sum -c CHECKSUMS` in `current` returned **26 OK** after installation and again before cleanup. Relevant installed SHA-256 values: Dope executable `4da681ad54afcd419958ce59dfd29f00be129a75af31ab9f73cd17e01212b32e`; Pocket worker `4ef79c799946b9f415738a9d72388b3ca94f34557658f402e2fb3c86cc4fd536`; Moonshine library `9522d8cf4aece4fd42f3f7315328013bdf1b6a18d36aab7cbcfb6e822383de48`. The installed checksum list also covered the eight Moonshine model files, full Pocket weight, tokenizer, Alba/Anna states, licenses/notices, launcher and service unit. `pocket-tts --version` returned `3.3.0`, the version mismatch already pinned in C1's v4.0.1 release record. The installed worker's Ready path checked the C1 Moonshine C ABI `30000`, CPU runtime and exact asset hashes; C1 independently identified Moonshine wheel 0.1.6 and bundled ONNX Runtime string 1.23.2. No independent new ABI or CPU instruction trace was run in C7.

Fresh `config.env` was 0600 under a 0700 agent home. It selected enabled push-to-talk, native Moonshine English Small Streaming on CPU, native Pocket `english_18m_2026-10` on CPU, voice `alba`, and speed 1.0. The first offline installed daemon reported both workers Ready at epoch 1, PIDs **8345** (Moonshine) and **8322** (Pocket), each an exact child of daemon PID **8289**. The installed binary and worker paths resolved under the versioned application tree. Its `$XDG_RUNTIME_DIR/dope-agent.sock` was a 0600 same-UID Unix socket in a 0700 directory. `/proc/<daemon>/net/tcp{,6}` had no TCP listener in this first speech-only namespace. The different-UID rejection path was covered by source checks, not by a second Unix account in C7.

`voice probe /tmp/dope-c7.nFkR7r/two_cities_16k.wav` through the installed daemon returned a nonempty final transcript ending “the age of forty” and **140,204 bytes** of validated Pocket WAV, without playing or saving generated audio. The 8-second mono 16 kHz fixture was derived on the host from the prior known `two_cities.wav` fixture and explicitly saved only under the bounded temporary test directory. The first attempted probe named C1's old `/tmp` stage, which had been removed; that fixture-path error was corrected before the successful installed probe.

The `.desktop` entry launched the installed Slint executable with `gtk-launch dope-agent` while the test namespace remained alive; PID **17727** and an X11 `dope-agent.dope-agent` window were observed. An earlier launcher invocation exited as its short-lived bubblewrap command ended and left no window; the explicit held namespace resolved that test-harness lifetime issue. The desktop used the temporary HOME/runtime, host X11 socket, and host Pulse Unix socket. It did not use an owner-profile daemon or public speech port.

## P7 monitor reproduction and live local provider

The first monitor reproduction used the same physical default speaker sink and its `.monitor` source. An installed Pocket `generate` command made a bounded **3.6-second** Alba question fixture: “What is two plus two? Answer in one short sentence.” During direct capture, `pactl` observed sink input on sink 58 and monitor source output on source 58 simultaneously at 1.5 and 3.0 seconds. The explicit monitor fixture held **128,000 PCM bytes / 4.0 seconds**, peak absolute PCM16 **17,063**, RMS **2,956.2**; installed `voice probe` returned “you What is two plus two? Answer in one short sentence.” A 5.5-second XTest hold on the installed Slint voice control also produced the question transcript. With the reasoning model not yet available, the UI accurately showed the provider connection failure and kept text available. Thus P7's earlier empty transcript was **not reproduced**, but its original FAIL is not revised.

The owner's LM Studio API had no reasoning model loaded during C7. For live checks, a **test-owned** `llama-server` from local LM Studio backend `1.1.0-dev` (`59b7165`) ran inside the same blocked network namespace as the temporary daemon. It loaded only the existing local GGUF at `/mnt/llm-models/lmstudio/lmstudio-community/gemma-4-26B-A4B-it-QAT-GGUF/gemma-4-26B-A4B-it-QAT-Q4_0.gguf`, SHA-256 `a586dac572e606b1f2ad0011f7465aa1dffdb0f6516c5b5809fab35857865389`, with CPU layers, 8192 context, and exact API alias `google/gemma-4-26b-a4b-qat`. `/v1/models` reported that ID; the temporary config selected `http://127.0.0.1:1234/v1/chat/completions` and that exact model. The only TCP listener visible in the daemon's namespace was **127.0.0.1:1234** for this reasoning provider. No public speech listener appeared. This was a separate local reasoning provider, not a packaged model or an owner LM Studio load.

A first live UI monitor turn on the physical sink produced an unrelated continuation. A Firefox YouTube stream was observed on the same sink, so the monitor could hear both streams; this is a plausible contamination, not a proven product defect. A task-owned Pulse null sink, looped to the same physical speaker, then isolated only the known fixture for the capture route. Its IDs **536870913/536870914** were unloaded after the test. At 1, 2 and 3 seconds, the task sink input and both monitor outputs were observed concurrently. The parallel bounded monitor observer measured **128,000 bytes / 4.0 seconds**, peak **17,260**, RMS **2,957.1**. The installed UI transcribed the intended question, displayed “Two plus two is four,” and reported completed spoken playback. The agent's output sink input appeared **2.747 seconds after release** and ended at **4.538 seconds**. This is one successful installed, test-sink-to-physical-speaker spoken turn, not a physical-microphone turn.

Four further warm turns through that private monitor source all showed a nonempty question transcript, the correct four answer, and completed audio playback in installed Slint screenshots. Release-to-first-agent-sink-input values for the five successful monitor turns were **2.747, 4.116, 3.592, 3.723, 3.775 seconds** (median **3.723**, sample count **5**); the first passed the proposed under-3-second goal and four missed it. These values are Pulse sink-input observation, not acoustic first-sound measurement. No five-cold end-to-end set was collected.

Selected live installed CLI checks through the same daemon/provider also passed: `ask 'What is two plus two?...'` returned “Two plus two is four”; a text follow-up after the spoken turn recalled that arithmetic question; `ask --file` read a selected bounded text fixture and returned its grounded bird name `Kestrel`; `ask --output` with `n` left the selected file at zero bytes, then with `y` wrote exactly `C7 APPROVED` (11 bytes). The latter two actions had explicit user-selected paths and one-use approval; no speech tool approval was qualified. This checks the selected local provider route and tool boundary, not provider cancellation or owner-installed behavior.

## Physical microphone failure and stop

The selected physical SoundWire source was `alsa_input.pci-0000_c1_00.5-platform-amd_sdw.HiFi__hw_amdsoundwire_4__source` (source 59), with speaker sink 58. A direct known-utterance observation showed simultaneous physical mic source output and speaker sink input at 1, 2 and 3 seconds. A bounded explicit mic fixture held **128,000 bytes / 4.0 seconds**, peak PCM16 **12,956**, RMS **2,814.2**; the physical speaker monitor observer held the same bytes/duration, peak **24,702**, RMS **4,208.8**. The installed probe transcribed the mic recording as “My name is my brother. What is 2+2? You probably already know this name.” It retained the arithmetic question but failed the reference transcript.

The first installed **physical-microphone Slint** hold lasted **5.5 seconds** while the known Pocket question played through sink 58. `pactl` showed the UI recorder on physical source 59 and the fixture on sink 58 concurrently at 1, 2 and 3 seconds. No agent playback sink input appeared in the **18 seconds** after release. The UI ended with “Text answer complete; no speakable phrase.” With opt-in SQLite enabled solely in the temporary profile, the saved completed turn provided its exact text: user transcript **“So, uh, what is two plus two? Is this what it's like to use a vision? Answer a one”**; answer began **“Two plus two is four”**, then continued with an unrelated explanation of computer vision. This is a material accuracy and microphone-to-speaker failure despite an answer containing the correct arithmetic fact. The observed Firefox stream on sink 58 could have entered the physical microphone acoustically; the specific cause was not proven. No code fix or retry beyond this failed physical UI gate was made.

## Privacy, resources, targets, and remaining gate

With `DOPE_MEMORY_ENABLED` absent, the isolated home had only its private `config.env`, with no database, WAV, or app log. After explicitly setting `DOPE_MEMORY_ENABLED=true` in that **temporary** config and restarting the temporary daemon, `memory.db` was created at the locked path with mode 0600; only the completed physical UI turn was present. Raw capture and synthesis stayed in memory through the app. Explicit bounded test WAVs and X11 screenshots lived outside the agent home under `/tmp/dope-c7.nFkR7r`; they were removed during cleanup. A real restart-and-recall check was **not run** after the material failure.

One five-second idle `/proc` interval after the failed turn showed daemon **11,416 KiB RSS**, Moonshine worker **393,104 KiB**, Pocket worker **130,528 KiB**, and reasoning provider **1,364,536 KiB**; each advanced **0.00 CPU seconds** over that interval at clock-tick resolution. The provider model's file-backed pages and host memory pressure make this a narrow sample, not sustained resource qualification. The desktop had already exited with its held launcher namespace before this interval, so no desktop RSS sample is claimed.

| VOICE.md proposed target | C7 observation |
| --- | --- |
| Hotkey-to-listening <100 ms | No installed Cinnamon/optional hotkey sample. |
| Release-to-final-transcript <500 ms | Not independently timestamped for UI turns. |
| Eligible phrase-to-first-audio <300 ms | First token and eligible phrase were not independently timestamped. |
| Release-to-first-audio <3 s | Five warm monitor turns: 1/5 below target; median 3.723 s. Physical mic turn: no audio. |
| Local playback stop <150 ms | Not exercised after the material failure. |
| Idle CPU <1% | One five-second tick-resolution interval measured 0.00 s for sampled task processes; no sustained distribution. |

**Evidence tiers:** source/mock **PASS**; native packaged speech and private-monitor runtime **PASS for the checks run**; selected live reasoning/provider/tool path **PARTIAL**; isolated installed physical microphone-to-speaker **FAIL**; owner's installed profile **NOT TESTED**. **Overall C7 FAIL.** Clean-install exact assets and managed workers were demonstrated, but exact physical-input accuracy, speakable response, and repeatability were not. Cold load, first-token/phrase, hotkey, Pin/Sticky, long structured answers, capture/STT/inference/playback/approval interruption, unavailable input/output/model/worker and recovery, external-provider choice under failure, Settings save/restart, provider settlement after cancellation, and real SQLite restart recall were not advanced after the stop gate. Source tests and prior C receipts remain their own narrower evidence.

**One next step:** repeat the failed installed physical-microphone UI turn in a controlled quiet Cinnamon session with unrelated speaker streams paused, recording per-utterance capture byte count/level and the final transcript before resuming the remaining C7 gate. If the known utterance is still corrupted, investigate that physical capture route before making a focused change.

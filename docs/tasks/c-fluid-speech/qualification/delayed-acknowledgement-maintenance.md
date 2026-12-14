# Delayed acknowledgement maintenance — 2026-12-16

Source verification and release build: **PASS**. Installation: **STOPPED — staging permission rejection**. The new executable is **not installed or running**. Physical audio and audible timing are **NOT TESTED**. This is separately authorized maintenance; the learner checkpoint remains **MVP 4.1**. Historical F2/F4, P7 and C7 receipts are unchanged.

## Starting state and preservation

Starting HEAD: `6f568ac02e9dff3aba5cb14c572f69702c3b1c3b`. The complete starting working tree, including the following owner changes, is the release input. No commit, push, reset, stash, clean, amend or staging was performed.

```text
 M README.md
 M docs/ARCHITECTURE.md
 M docs/CONFIG.md
 M docs/COURSE.md
 M docs/ROADMAP.md
 M docs/VOICE.md
 M docs/tasks/c-fluid-speech/qualification/orchestration-progress.md
 M src/context/agent_context.rs
 M src/desktop/activation.rs
 M src/desktop/hotkey.rs
 M src/desktop/mod.rs
 M src/desktop/settings.rs
 M src/inference/mod.rs
 M src/inference/request.rs
 M src/inference/stream.rs
 M src/main.rs
 M src/moonshine.rs
 M src/voice_capture.rs
 M src/voice_phrases.rs
 M ui/assistant.slint
?? docs/tasks/c-fluid-speech/01-capability-routing.md
?? docs/tasks/c-fluid-speech/02-acknowledgement-and-progress.md
?? docs/tasks/c-fluid-speech/03-reasoning-and-recovery.md
?? docs/tasks/c-fluid-speech/04-integration-qualification.md
?? docs/tasks/c-fluid-speech/05-orchestrator.md
?? docs/tasks/c-fluid-speech/README.md
?? docs/tasks/c-managed-tts/qualification/C7-installed-qualification.md
?? src/voice_audio.rs
```

Evidence: `/tmp/dope-agent-delayed-ack-20261216-154225/`. `owner-files.tar`, `owner.diff`, `hashes.json`, `start-status.txt` and `start-head.txt` preserve the baseline. `task-over-owner.diff` separates this maintenance from the starting edits; `build-inputs.json` records all source/UI/Cargo/build inputs, including untracked source. Before packaging, all 22 baseline paths outside the six shared edited files remained byte-identical. The owner's 56 desktop and five Slint added/replaced lines remained present. `docs/COURSE.md` is byte-identical to the starting file.

## Implementation

- `src/desktop/mod.rs`: start the existing single Ask immediately; clear temporary progress; schedule a request-bound Slint timer using a monotonic deadline. Validate exact generation, processing/settling state and visibility before announcing. Shared acknowledgement invalidation covers text and voice, approval, terminal success/failure, eligible answer phrase, cancellation, dismissal, replacement, failed worker launch and shutdown.
- `src/desktop/acknowledgement.rs`: two-second eligibility, at-most-once display/speech admission, checks before synthesis and playback, and the existing separate synthesis ID/playback stop token. Slint's millisecond clock is rounded conservatively by at most two milliseconds so eligibility cannot be checked prematurely. No timer wait is inserted into model or answer speech work.
- The existing serial speech worker consumes acknowledgement/answer work from the bounded two-slot channel. Ready answers invalidate queued cues before enqueueing speech. A weak timer sender cannot hold the channel open or delay worker completion. Cue failures do not poison answer speech or consume an answer phrase ID.
- `ui/assistant.slint`: subdued “Processing…” status immediately, without acknowledgement text in the transcript. Only voice requests enqueue the spoken cue.
- `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/VOICE.md`: current behavior and limitations. No provider/prompt, dependency, settings, database, cancellation/settlement protocol or future lesson change.

Provisional text remains distinct from the canonical final answer. Acknowledgements remain outside Ask/model messages, conversation history and opt-in durable memory. Two seconds is an initial threshold, not a guarantee that all simple questions finish before it.

## Checks

| Check | Result |
| --- | --- |
| `cargo test --locked --offline --all-targets delayed_ack` | 7 passed; zero failures; deterministic deadline/lifecycle/queue checks |
| `cargo test --locked --offline --all-targets f2_` | 5 passed; zero failures; synthesis/playback cancellation and provider/memory boundary |
| `cargo fmt --all -- --check` | PASS after formatting |
| `cargo check --locked --offline --all-targets` | PASS; repeated by final verification |
| `CARGO_NET_OFFLINE=true make verify` | PASS: formatting, all-target check, strict Clippy, 169 tests passed / 0 failed / 5 ignored; seven example targets have zero tests |
| `git diff --check` | PASS |
| `cargo build --release --locked --offline` | PASS; complete working tree, optimized binary |

The five ignored tests require pinned native fixtures or speaker/monitor execution. No ignored test was activated. Tests cover no early synthesis/playback, one slow-request cue, both orderings at the deadline, an answer during synthesis/playback, invalidation and stale generation/hidden-state rejection, one Ask worker, cue failure followed by the answer, timer-independent queue closure, and no saved or model-visible acknowledgement. These are source/synthetic checks, not observed acoustic latency or graphical end-to-end acceptance.

## Installation and runtime

Built archive version: **`0.1.0-29ec9f9ec35c`**, 262,007,233 bytes, SHA-256 `83bcf6a26e3782baa80ad8d192ccec1c9ecddc20036149ae34608663854ebf74`. Release executable SHA-256: **`569f272d027f09f32ecf841e1090d3ec7e26bb5bcc2b1080c4bc40e7fd636699`**. The package builder validated the pinned manifest against the existing installation's local assets; all 26 extracted payload hashes passed. No model download occurred. The archive and extraction remain at `/dev/shm/dope-agent-delayed-ack-i0hsl3p4/`; this temporary-memory location avoids consuming the root filesystem's approximately 1.2 GiB remaining space and does not survive a reboot.

**Installation attempt failed and was not retried.** `/bin/sh /dev/shm/dope-agent-delayed-ack-i0hsl3p4/archive/install.sh` returned 1 with no output. Read-only diagnosis found that the archive stores payload directories as 0755, but Python `tarfile.extractall(..., filter="data")` omitted their permissions and created directories using the host's group-writable defaults, producing 0775. The installer's initial `verify_tree` correctly rejected `find -perm /022`. This was a task-owned staging/extraction error, not a source-test failure or corrupted asset. No production permission check was weakened. The user's stop-on-material-failure boundary was honored: no chmod, re-extraction, installer retry, service restart or desktop restart followed.

After the refusal, read-only checks confirmed:

- **Current installed version remains `0.1.0-bf4991930ca6`**; all 26 original package hashes passed before the attempt. No new installed version directory exists. `previous` still resolves to **`0.1.0-721b7147984a`**. Neither old version was removed.
- Daemon PID **105391**, service **active/running**; IPC `ping` returned **`pong`**. Managed Moonshine **Ready** at epoch 1 / PID **105419** and Pocket **Ready** at epoch 1 / PID **105414**. These are existing-runtime readiness checks, not validation of the new build.
- Desktop PID **101678** remains running. Both `/proc/105391/exe` and `/proc/101678/exe` resolve to the current old package and hash to **`49fdda34e17d67010bd1a51f31237037ce773a473524021c0a79648fbfeea66f`**, distinct from the new build. No claim that the fix is loaded is made.
- `config.env` bytes/mode (0600), service unit and launcher bytes/modes, and current/previous targets match their baseline. `memory.db`, WAL and SHM were absent initially and remain absent. No installed settings, providers or mute state were changed.
- Final source/UI/Cargo/build hashes match `build-inputs.json`; the release therefore contains the checked complete working tree. The course and all pre-existing untracked files remain preserved. The final diff was inspected against the baseline, including all owner additions in the two shared source/UI files.

Evidence includes `package.json`, `package-build.log`, `package-checksums.log`, `installed-start.json`, `installed-start-checksums.log`, `install-refusal.txt`, `dope-agent-delayed-ack-install.log`, `post-failure-preservation.json` and `post-failure-runtime.json` in the evidence directory above. The initial formatting check found ordinary formatting differences; formatting and all final checks passed. No source or runtime qualification was retried after a material failure.

Next separately resumed step: extract the already verified archive with its original 0755 directory modes, verify both permissions and hashes, then run the existing installer and perform the authorized daemon/desktop restart and binary/readiness checks. Installation/restart remains incomplete in this receipt.

## Limits

No microphone, speaker, playback, speech probe, model request, provider change, model download or mute-setting change was used for this maintenance. Managed worker Ready is separate from physical audio acceptance. Actual cue onset/interruption and final-answer acoustic timing still require a separately authorized physical test; cancellation retains the existing runtime/IPC settlement behavior. The earlier failed physical qualification receipts remain unchanged.

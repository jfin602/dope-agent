# Mentor Mode hands-off closeout — partial qualification

Date: 2026-12-29. Worktree: `codex/mentor-integration`, parent `9979ef2`. **Overall: PARTIAL; do not integrate or call Mentor Mode complete.** The owner checkout remains clean at `b521393`; its installed service remains on `0.1.0-10be395014f9`. The learner checkpoint, owner config, general `memory.db`, and registered project databases were not changed for this qualification.

## Source

This pass fixes two problems found during qualification. The selected-project reference sent to the background observer now carries the confirmed root path, along with the selected name, as untrusted context data. A project workspace tool round now charges the five-second read/list budget for actual workspace operations, excluding time spent waiting for the reasoning model between rounds. The same aggregate budget and each operation's hard deadline remain enforced. Focused tests for the observer reference and workspace budget passed. `CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-final-target CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 make verify` passed formatting, all-target check, strict Clippy and **361 passed / 0 failed / 8 ignored**. `git diff --check` and `systemd-analyze --user verify packaging/dope-agent.service` passed. The Task 10 prompt now records the owner's prohibition on the fullscreen fixture.

## Exact model and brain isolation

The installed disposable build `0.1.0-d4858d5b8dbc` used only the owner's configured local `google/gemma-4-26b-a4b-qat` endpoint, without a model download or substitution. It ran with a private HOME/runtime directory and separate disposable A and B roots and databases. General memory began enabled; three stores had distinct inodes and mode 0600. Terminal Diagnostics remained Off after project selection. A learner-first Rust string-slice turn completed in **65.71 s**, gave an exercise, hint and observable checks, waited for the learner's code, and made no claim to have run code or tests. A study cue was acknowledged in A in **23.53 s**. Two B turns failed with `Project read timed out` (**13.96 s**, **19.31 s**), leading to the workspace-budget fix. With the rebuilt installed package, B correctly reported no study cue (**28.78 s**); switching back to A via CLI/IPC took about **0.09 s**; A recalled its exact cue (**10.52 s**). A correction through the installed memory command advanced the document revision, and the model returned only the corrected cue (**20.24 s**). A General search did not retrieve the A correction. No cross-brain record was found in the disposable stores.

At 1024 output/headroom tokens, one short lesson completed in **107.74 s**, but the full A→B→A and correction sequence was not qualified at that setting. The complete successful sequence above used 2048/2048 in the disposable profile. The owner's 512/512 setting remains unchanged and has prior incomplete-answer failures; no smallest reliable owner setting is established. These are complete installed request times, not first-token latency.

## Native desktop and screen

Prior Task 10 receipts cover native project create/select, selected-brain Memory, header, settings, button tooltips and independent Pin/Sticky. In this pass a disposable installed Slint window showed the selected A header and Screen monitor Off after startup, including a saved legacy `DOPE_SCREEN_MONITOR_ENABLED=true`; one checkbox action armed it. One exact-model A observation was stored in A only, with the selected name/root context. A and B database bytes contained no `data:image`, `image_url` or `base64,` marker. This is limited evidence, not a complete screen gate.

**Safety incident and stop:** The fullscreen `ALPHA STUDY - DISPOSABLE PROJECT` cover test trapped the owner's desktop and forced a computer restart. The owner explicitly prohibited running it again. No cover process remained after the restart. This fixture is retired. The same-session failure/retry, active A→B observation settling, and post-revoke no-capture checks were not completed and remain **OPEN**. No further fullscreen or screen-cover test was run after the owner's correction.

## Physical voice

The owner previously confirmed voice works. Prior installed prerecorded STT/TTS checks established worker readiness, but they do not establish this pass's physical push-to-talk and playback behavior. Stop and project switching during capture, transcription, generation, synthesis and playback remain **OPEN**. No microphone or speaker action was attempted after the owner's correction.

## Sandbox and security

The earlier Task 10 receipt records an installed executable plus real bubblewrap/cgroup positive diagnostic using a mock provider, with separate project-root and terminal grants and one-use command approval. This pass did not complete the exact-model diagnostic proposal or the full installed traversal, symlink, mount, special-file, environment, network, timeout, output-cap, revoke and descendant-cleanup matrix. The installed security gate remains **OPEN**. No owner file or credential was used as a destructive fixture.

## Installed package, resources and owner service

Before the restart, the current source was packaged offline with 23 pinned speech assets and installed only under a disposable HOME. The package contained 26 payload files; the installed binary SHA-256 was `644dadce1305c77917f76569f068f79962ce7e9c16f9900ebca431ea6e17c93f`. The disposable package and profile were under `/dev/shm` and did not survive the computer restart. The owner installation remained `0.1.0-10be395014f9`; its user service was active after the restart. No owner installation, config budget change, service restart, database migration or branch integration was attempted.

Installed CLI/IPC switching had one approximately **0.09 s** A return sample. Earlier receipts contain more installed/source switch and idle resource samples. A native button-to-header distribution and sustained idle/active CPU/RSS, model/GPU, background plus voice measurements remain **OPEN**. No undocumented latency target is asserted as passed.

## Final gate decision

**OPEN:** safe native background retry/settling/revoke; physical voice and cross-brain interruption; exact-model installed diagnostic and complete security matrix; current installed native UI/voice path; sustained resource and native button latency; guarded owner installation and smoke check. The fullscreen safety incident prevents a clean native screen acceptance. The owner checkout remains untouched and the Mentor branch stays isolated. Reconsider integration only after every required gate is safely qualified.

# C3 — Managed Moonshine transcription

Status: **WAITING — implementation prompt only**. Requires C1 and C2 receipts. Read [stack rules](README.md), `AGENTS.md`, `docs/VOICE.md`, `docs/CONFIG.md`, current source and prior receipts. Implement **only C3**, write `qualification/C3-moonshine-stt.md`, then stop.

## Task

Add a daemon-owned native Moonshine English Small Streaming CPU adapter using the C1-pinned runtime/assets and C2 private audio path. Load once and reuse while the selected profile is active; validate exact model files and runtime identity before reporting readiness. Reuse the existing mono 16 kHz PCM16, 30-second cap and final-only transcript semantics. Reject malformed/silent/empty results explicitly without submitting an Ask. Keep capture and speaker ownership in the Slint client; the model receives only one bounded completed utterance. Do not add Python, another model, a public server or raw-audio files.

Revisit the failed [P7 monitor capture](../mvp4/qualification/P7-full-voice-experience.md): in an isolated device test, observe the selected source, capture duration/byte count and privacy-safe signal level while a known fixture plays. Preserve the original failure receipt. Fix only a demonstrated capture/routing defect if one is found, with a focused regression test; do not assume native Moonshine alone fixes the empty transcript. Use real microphone/speaker operations only under the owner's existing authorization for isolated device tests, and leave the installed service/config untouched.

Starting points: `src/voice_capture.rs` (Ctrl+F `pub(crate) struct Capture`), `src/desktop/mod.rs` (Ctrl+F `config.transcribe(&wav)`), `src/voice.rs` (Ctrl+F `validate_wav`), plus the C2 speech service. Keep Pocket and packaging for later tasks.

## Gate

Offline prerecorded final transcript, exact model/CPU evidence, repeated requests without per-turn reload, missing/corrupt model, silent input, timeout/cancel and no raw audio persistence. Report a native capture result separately from direct-fixture accuracy. Run format check, `cargo check --all-targets`, focused tests and full source gate when appropriate. If the original P7-style capture still returns empty, mark PARTIAL/FAIL and stop; no end-to-end GREEN claim.

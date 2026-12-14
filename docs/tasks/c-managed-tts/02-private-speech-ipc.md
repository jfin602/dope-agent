# C2 — Private speech IPC and desktop routing

Status: **WAITING — implementation prompt only**. Requires a C1 receipt with exact native asset identity. Read [stack rules](README.md), `AGENTS.md`, `docs/VOICE.md`, `docs/TOOLS.md`, `docs/MEMORY.md`, current source and C1 receipt. Implement **only C2**, write `qualification/C2-private-speech-ipc.md`, then stop.

## Task

Move the desktop's transcription and synthesis calls behind the existing Dope Agent daemon. Define the smallest typed speech request/status contract with exact utterance/turn identity, bounded audio lengths, explicit terminal/error responses and cancellation ownership. The existing 4096-byte JSON frames cannot carry a 30-second WAV: add a bounded binary stream or another private in-memory Unix-socket transport under `$XDG_RUNTIME_DIR`; check peer UID, socket ownership/mode, lengths, timeouts and backpressure. Do not write raw WAV to disk, log text/audio, expose a TCP speech port, or create another daemon. Preserve the existing tool approval exchange and `AskStream` ordering.

At this stage, keep the **explicitly configured external Voice Lab adapter** as the daemon's temporary backend, so the existing user's path remains usable. The desktop must no longer issue direct `/api/transcribe`, `/api/tts` or `/api/generated.wav` requests. Daemon status distinguishes configured endpoint from observed reachable/loaded identity; do not claim the latter from the config. Give the desktop and CLI a visible, bounded speech status/error result. Keep synthesis serialized while the old shared Voice Lab result slot is used. Tests should use fixture bytes and a local mock; no model or real device is required for this gate.

Starting points: `src/desktop/mod.rs` (Ctrl+F `config.transcribe(&wav)` and `config.synthesize(&phrase)`), `src/voice.rs` (Ctrl+F `pub(crate) fn transcribe`), `src/ipc.rs` (Ctrl+F `MAX_FRAME_BYTES` and `SO_PEERCRED`), `src/protocol.rs` (Ctrl+F `pub enum Request`). Change only the voice transport and affected client calls; do not implement bundled native inference or installer in C2.

## Gate

Test same-user success, different-UID rejection where feasible, oversize/short/invalid frames, disconnects, concurrent synthesis serialization, stale utterance IDs, cancellation, no audio files/log payloads and legacy text/CLI/approval regressions. Run format check, `cargo check --all-targets`, targeted tests and `make verify` if the working tree is safe to format. Report counts and source/mock tier. C2 does not pass native or installed voice qualification.

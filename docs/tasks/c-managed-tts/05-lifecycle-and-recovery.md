# C5 — Daemon speech lifecycle and recovery

Status: **WAITING — implementation prompt only**. Requires C1–C4 receipts. Read [stack rules](README.md), `AGENTS.md`, `docs/ARCHITECTURE.md`, `docs/VOICE.md`, current source and prior receipts. Implement **only C5**, write `qualification/C5-lifecycle-and-recovery.md`, then stop.

## Task

Make the one Dope Agent daemon own the bundled speech subsystem lifecycle. On startup, validate assets, start/load and warm the selected native STT/TTS runtimes once, then expose **observed** `loading`, `ready`, `unavailable` with reason, and `disabled by user` states through same-user IPC. Keep the daemon's text/Ask path responsive while speech loads or fails. If a worker is used, retain its exact child PID/handle, monitor exit, stop only that child on shutdown or explicit profile change, and use bounded retry/backoff after failure. Never kill an externally started Voice Lab or Pocket process. Do not turn voice availability into a claim that the separate reasoning model is ready.

Tie worker restart and audio results to an epoch or request identity so late results cannot settle a newer utterance. Preserve P5 exact-turn cancel/settlement and approval semantics; a crash or uncertain turn must not trigger duplicate Ask, replay an action or save an incomplete exchange. Avoid holding memory/turn mutexes across model load, speech work or restart waits. Use privacy-safe timings and resource metrics, not raw audio, transcripts or answer text in logs. Existing explicit external-provider mode remains separate and is never chosen automatically after bundled failure.

Starting points: `src/agent.rs` (Ctrl+F `pub fn run`), `src/ipc.rs` (Ctrl+F `pub fn poll`), `src/protocol.rs` (Ctrl+F `TurnStatus`), `src/voice_capture.rs` (Ctrl+F `VoiceState`), plus C2–C4 modules. Keep installer and settings migration for C6.

## Gate

Isolated tests for cold load, warm reuse, missing/corrupt assets, worker crash, bounded restart/backoff, daemon restart, disabled mode, cancellation at capture/STT/TTS/approval, subsequent request admission and external-process preservation. Measure startup/RSS/CPU with real native runtimes when available; mock timing alone is not resource qualification. Run format check, `cargo check --all-targets`, targeted tests and `make verify` when safe. Report exact source/mock and native results separately.

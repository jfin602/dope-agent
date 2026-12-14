# C4 — Managed Pocket synthesis

Status: **WAITING — implementation prompt only**. Requires C1–C3 receipts and a passing native STT gate. Read [stack rules](README.md), `AGENTS.md`, `docs/VOICE.md`, current source and prior receipts. Implement **only C4**, write `qualification/C4-pocket-tts.md`, then stop.

## Task

Integrate Kyutai's C1-qualified standalone **Rust** Pocket runtime with exact local `english_18m_2026-10` full weights, tokenizer and Alba/Anna voice states. Use an in-process adapter or a daemon-owned worker over private same-user Unix IPC; the stock unauthenticated TCP `/tts` server and arbitrary `voice_url` are not acceptable. If a narrow fork is required, pin its source revision and patch, retain MIT notices, and explain the Rust ownership/process tradeoff. Disable built-in network fetch and `weights_path_without_voice_cloning` fallback; startup must fail visibly on missing/wrong full weights. No hidden switch to the public no-cloning checkpoint, Python server, cloud speech or another voice.

Return request-scoped bounded mono PCM/WAV with exact utterance/phrase ID and verified format to C2. Reuse the desktop's speech queue and stop behavior; do not use Voice Lab's shared `/api/generated.wav`. Keep only a bounded number of requests, serialize model access if needed, and reject late audio after cancellation. Do not alter tool permissions, model inference, memory or text UI.

Starting points: `src/voice.rs` (Ctrl+F `pub(crate) fn synthesize` and `MAX_TTS_BYTES`), `src/desktop/mod.rs` (Ctrl+F `config.synthesize(&phrase)`), C1 manifest and C2 transport. Support only the pinned `alba`/`anna` selection and speed `1.0` until a separate capability gate proves more.

## Gate

Offline fixed text with Alba and Anna, exact weight/voice identity, valid bounded 24 kHz WAV if that is what this pinned runtime actually emits, repeated synthesis, cancellation during generation, concurrent-request ordering, corrupt/missing file, no network attempt and no raw WAV on disk. Compare observed format and timing to the current Voice Lab contract; do not demand byte-identical stochastic audio. Run format check, `cargo check --all-targets`, targeted tests and full source gate when appropriate. Record native runtime evidence separately from desktop playback and installed evidence.

# Pinned private Pocket Rust worker

This is a narrow source fork of Kyutai's standalone Rust Pocket runtime at
`kyutai-labs/pocket-tts` tag `v4.0.1`, commit
`a922b912dfa366975294afb568d815b305acde5d`, whose Cargo package reports
version `3.3.0`. Its `ptts` dependency remains pinned to
`7efa26973f81bba42cf2ace8da2c1eb9b605d54d` in `Cargo.toml` and
`Cargo.lock`. The upstream MIT notice is retained in `LICENSE`; the C1
dependency notice inventory is at
`../../docs/tasks/c-managed-tts/licenses/pocket-rust-NOTICES.txt`.

## C4 patch from that source

- Replace the CLI with one daemon-owned worker that accepts an inherited Unix
  socketpair, loads the full local model and both pinned voice states once, and
  returns request-scoped in-memory WAV. It does not bind TCP or write audio files.
- Remove remote download code, remove the no-cloning weight fallback field and
  branch, and reject remote or escaping paths. The only accepted config is the
  package's local `english_18m_2026-10.local.yaml`; the only selected voice
  states are package-local Alba and Anna. No embedded default model is built.
- Bound request text and WAV bytes. Include exact turn and phrase IDs in both
  socket frames. The daemon checks IDs and 24 kHz mono PCM16 WAV before delivery.
- Keep the upstream CPU tensor/model, tokenizer, safetensors and WAV writer code.
  Build for x86-64-v3 as the C1 runtime did. Network and HTTP dependencies are
  absent from this fork's direct dependency list.

Build with `cargo build --release --locked --offline` using the C1-pinned Cargo
sources. C4 qualification pins the resulting binary's hash in the release
manifest. The worker is launched only by the daemon; it is not a public command
or general-purpose voice-cloning API.

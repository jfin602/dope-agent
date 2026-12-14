# C1 — Pin assets and qualify native runtimes

Status: **WAITING — implementation prompt only**. Read [stack rules](README.md), `AGENTS.md`, `docs/VOICE.md`, `docs/CONFIG.md`, [bundled design](../mvp4/bundled-balanced-voice.md), current source, git status and P1/P7 receipts. Implement **only C1**, then write `qualification/C1-native-runtime-and-manifest.md` and stop. No install or service replacement.

## Task

Inspect the actual local Balanced cache and upstream release inputs. Produce a machine-readable, relocatable release manifest that pins every required Moonshine `.ort`/tokenizer/config file, Pocket `english_18m_2026-10` full weight at the verified revision, tokenizer, Alba/Anna local voice states, runtime artifacts, sizes, SHA-256 and license/source/attribution references. Do not copy developer absolute paths into the package contract. Record the GitHub Pocket v4.0.1 release/archive version mismatch and exact build/CPU requirements. Keep transitive runtime notices. This task may stage bounded copies in a temporary directory, but must not modify owner caches or use a fallback Pocket checkpoint.

Run the native Moonshine and Pocket runtimes **offline** against pinned local assets with synthetic/prerecorded WAV and text. For Pocket, use a local config with full weights, tokenizer and local default voice; disable the upstream fallback and any remote voice URL. Check that both `alba` and `anna` can synthesize, that output is bounded valid WAV, and that no network/HF cache access is needed. Qualify the actual binary/version used, not just the source language list. If the released Rust executable cannot meet this contract, report the exact gap and the smallest source-level adaptation needed; stop as BLOCKED rather than silently using Python or another model. Determine whether native runtime libraries/processes can be embedded or constrained behind private Unix IPC in later tasks; stock Pocket's open loopback server is not the final API.

Use `src/voice.rs` (Ctrl+F `const STT_MODEL`), `docs/tasks/mvp4/qualification/P1-runtime-and-config.md` (Ctrl+F `pocket_exact_weights` or `db04f0`), and the inspected Voice Lab manifest as starting points. Do not change the desktop, agent loop or user config in C1.

## Gate

Manifest paths resolve inside a staged package; hashes identify the exact bytes; all required voices and tokenizer are present; license/notice inventory is recorded. Report exact runtime commands, model revision/identity, transcript and WAV format, CPU evidence, file/network observations and failures. Run format check, `cargo check --all-targets` and focused manifest/runtime tests if source was added. A direct fixture result is **native runtime evidence**, not microphone or installed-app acceptance. Stop at the first material incompatibility and preserve its evidence.

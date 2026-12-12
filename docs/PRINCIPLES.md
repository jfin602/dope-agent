# Core product principles

Status: owner-directed product decision, 2026-12-12. These principles govern roadmap, scope and qualification. Dope Agent is a local-first, general-purpose personal computer assistant for Linux, not a coding agent.

## Voice

Voice is the primary interaction mode: summon, speak, hear an answer, interrupt, continue. Text remains fully useful for precision, accessibility, long/structured output and fallback. A persistent daemon is not an always-listening microphone. Start with explicit push-to-talk, release-to-send and press-to-interrupt.

## Memory

One continuous assistant, no mandatory chat/session selection. Persistence is not recall: index and retrieve relevant evidence across time, distinguish unrelated topics, record provenance, handle corrections and deletion, and keep the active model context bounded. Do not confuse model-generated claims with facts. User controls storage and permissions.

## Speed

Measure hotkey-to-listening, release-to-final-transcript, first token, first eligible phrase/audio, end-to-end latency, stop latency and idle/active resource use. Favor warm local runtimes, compact relevant context, streaming, bounded queues and no redundant model calls. Never fake responsiveness with fabricated results or false idle status.

## Accuracy

Recognize speech correctly, ground recall and answers in verified evidence, report actual tool outcomes, acknowledge uncertainty and ask when necessary. Corrections supersede older information. Do not sacrifice correctness or action safety for latency.

## Supporting invariants

Local-first privacy, independent configurable providers/models/devices, user-controlled memory, explicit permissions, minimal complexity, and measured qualification support all four principles. No cloud speech fallback or always-on recording. Keep the Slint desktop client, existing Rust daemon and single per-user config/database home. Every new capability should advance at least one principle without unnecessarily harming the others.

See [ROADMAP.md](ROADMAP.md), [VOICE.md](VOICE.md), [MEMORY.md](MEMORY.md) and [COURSE.md](COURSE.md).

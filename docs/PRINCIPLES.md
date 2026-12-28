# Core product principles

Status: owner-directed product decision, 2026-12-12. These principles govern roadmap, scope and qualification. Dope Agent is a local-first, general-purpose personal computer assistant for Linux, not a coding agent.

## Voice

Voice is the primary interaction mode: summon, speak, hear an answer, interrupt, continue. Text remains fully useful for precision, accessibility, long/structured output and fallback. A persistent daemon is not an always-listening microphone. Start with explicit push-to-talk, release-to-send and press-to-interrupt.

## Memory

One continuous assistant, no mandatory chat/session selection. Persistence is not recall: index and retrieve relevant evidence across time, distinguish unrelated topics, record provenance, handle corrections and deletion, and keep the active model context bounded. Do not confuse model-generated claims with facts. User controls storage and permissions. The sole memory/context authority is one SQLite hybrid document-relational **engine implementation**, reused across physically isolated brains: general assistant and one per explicitly created project. Text, voice, opted-in desktop observations, knowledge and episodes use its common lifecycle within the selected brain; project memories never leak into general or other projects. Selecting a project also activates a learner-first Mentor Mode. See [PROJECTS.md](PROJECTS.md) and [MENTOR.md](MENTOR.md). Continuous grounding means bounded event-driven awareness, not perpetual inference or unconsented recording. See [CONTEXT.md](CONTEXT.md).

## Speed

Measure hotkey-to-listening, release-to-final-transcript, first token, first eligible phrase/audio, end-to-end latency, stop latency and idle/active resource use. Favor warm local runtimes, compact relevant context, streaming, bounded queues and no redundant model calls. Interactive voice/text work takes priority over observation and consolidation; measure their incremental latency and resource cost. Never fake responsiveness with fabricated results or false idle status.

## Accuracy

Recognize speech correctly, ground recall and answers in verified evidence, report actual tool outcomes, acknowledge uncertainty and ask when necessary. Corrections supersede older information. Distinguish direct user claims, visible evidence, tool outcomes and model inference; attach provenance and freshness and do not invent screen state. Do not sacrifice correctness or action safety for latency.

## Supporting experience principle: customizable presence

The eventual primary desktop interface is an **optional animated companion**, not a mandatory chat/session window. Users control persistent, hotkey-only or background-only presence; the separate full Slint window remains available for settings, memory, permissions, and complex work. Presentation is replaceable; a single daemon owns memory, inference and authorization.

A pet must animate **verified** capture, thinking, actual audio playback, approval and error states, never falsely claim success or idle. Idle rendering must not compromise speech or local inference. Community-created packs are versioned inert data, not executable plugins or action grants. Optional jfin.dev sharing must not be required for offline use. See [COMPANIONS.md](COMPANIONS.md).

## Supporting invariants

Local-first privacy, independent configurable providers/models/devices, user-controlled memory, explicit permissions, minimal complexity, and measured qualification support all four principles. No cloud speech fallback or always-on recording. Keep the Slint desktop client, existing Rust daemon and single per-user application home holding general configuration/database and private per-project brain databases. Every new capability should advance at least one principle without unnecessarily harming the others.

The selected [bundled Balanced voice design](tasks/mvp4/bundled-balanced-voice.md) makes the installed daemon responsible for its own local speech runtime so speech does not require manual service setup. It preserves explicit microphone activation and an explicit choice for other local providers. This is a planned distribution change, not current installed behavior or proof that the separately configured reasoning model is ready.

See [ROADMAP.md](ROADMAP.md), [VOICE.md](VOICE.md), [MEMORY.md](MEMORY.md), [COMPANIONS.md](COMPANIONS.md) and [COURSE.md](COURSE.md).

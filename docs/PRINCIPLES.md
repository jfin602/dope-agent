# Core product principles

Status: owner-directed product decision, 2026-12-12. These principles govern roadmap, scope and qualification. Dope Agent is a local-first, general-purpose personal computer assistant for Linux, not a coding agent.

## Voice

Voice is the primary interaction mode: summon, speak, hear an answer, interrupt, continue. Text remains fully useful for precision, accessibility, long/structured output and fallback. A persistent daemon is not an always-listening microphone. Start with explicit push-to-talk, release-to-send and press-to-interrupt.

## Memory

One continuous assistant with user-controlled chats inside each brain. A new chat starts fresh conversational context; eligible saved knowledge remains a separate, visible per-chat choice, and another chat's raw dialogue enters only by explicit one-turn reference. Persistence is not recall: index and retrieve relevant evidence across time, distinguish unrelated topics, record provenance, handle corrections and deletion, and keep the active model context bounded. Do not confuse model-generated claims with facts. User controls storage and permissions. The sole memory/context authority is one SQLite hybrid document-relational **engine implementation**, reused across physically isolated brains: general assistant and one per explicitly created project. Text, voice, opted-in desktop observations, knowledge and episodes use its common lifecycle within the selected brain; project memories never leak into general or other projects. Selecting a project also activates a learner-first Mentor Mode. The chat implementation is merged into `main`, with source/fixture evidence and live and installed acceptance open; see [CHATS.md](CHATS.md), [PROJECTS.md](PROJECTS.md) and [MENTOR.md](MENTOR.md). Continuous grounding means bounded event-driven awareness, not perpetual inference or unconsented recording. See [CONTEXT.md](CONTEXT.md).

## Speed

Measure hotkey-to-listening, release-to-final-transcript, first token, first eligible phrase/audio, end-to-end latency, stop latency and idle/active resource use. Favor warm local runtimes, compact relevant context, streaming, bounded queues and no redundant model calls. Interactive voice/text work takes priority over observation and consolidation; measure their incremental latency and resource cost. Never fake responsiveness with fabricated results or false idle status.

## Accuracy

Recognize speech correctly, ground recall and answers in verified evidence, report actual tool outcomes, acknowledge uncertainty and ask when necessary. Corrections supersede older information. Distinguish direct user claims, visible evidence, tool outcomes and model inference; attach provenance and freshness and do not invent screen state. Do not sacrifice correctness or action safety for latency.

## Supporting experience principle: customizable presence

The eventual primary desktop interface is an **optional animated companion**. Users control persistent, hotkey-only or background-only presence; the separate full Slint window remains available for chats, transcripts, settings, memory, permissions, and complex work. Ordinary voice/pet use exposes a compact current-chat indicator and New Chat action without requiring a chat list on every turn. Presentation is replaceable; a single daemon owns memory, inference and authorization.

The source full-window turn view shows observed, bounded work activity while an answer runs and collapses it after verified completion. It keeps the final answer distinct, labels uncertain outcomes truthfully and leaves saved/exported chat history limited to eligible completed exchanges. Source and disposable Slint component checks passed; interactive native, live and installed acceptance remain open. See [CHATS.md](CHATS.md#live-turn-presentation--source-and-fixture-qualified).

A pet must animate **verified** capture, thinking, actual audio playback, approval and error states, never falsely claim success or idle. Idle rendering must not compromise speech or local inference. Community-created packs are versioned inert data, not executable plugins or action grants. Optional jfin.dev sharing must not be required for offline use. See [COMPANIONS.md](COMPANIONS.md).

## Supporting invariants

Local-first privacy, independent configurable providers/models/devices, user-controlled memory, explicit permissions, minimal complexity, and measured qualification support all four principles. No cloud speech fallback or always-on recording. Keep the Slint desktop client, existing Rust daemon and single per-user application home holding general configuration/database and private per-project brain databases. Every new capability should advance at least one principle without unnecessarily harming the others.

The selected [bundled Balanced voice design](tasks/mvp4/bundled-balanced-voice.md) makes the installed daemon responsible for its own local speech runtime so speech does not require manual service setup. It preserves explicit microphone activation and an explicit choice for other local providers. The installed Moonshine and Pocket workers reported Ready and a prerecorded packaged probe passed; physical microphone-to-speaker behavior and the separately configured reasoning model remain unqualified.

See [ROADMAP.md](ROADMAP.md), [VOICE.md](VOICE.md), [MEMORY.md](MEMORY.md), [COMPANIONS.md](COMPANIONS.md) and [COURSE.md](COURSE.md).

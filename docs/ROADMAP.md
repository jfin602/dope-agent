# Dope Agent: MVP-first roadmap

## Product goal and current baseline

Build one local-first assistant for Linux Mint/X11. A configurable global shortcut summons a small popup; the user types a request, sees a local model response, and can dismiss and reopen the popup without resetting the daemon's working conversation. The daemon owns conversation state. Clients are replaceable; there is no mandatory chat or session selector.

**Implemented in source:** the `run`, `ask`, `ping`, `uptime`, `help`, and `version` CLI commands; one daemon with JSON-over-Unix-socket IPC; blocking requests to a configured local chat-completion endpoint; a five-exchange in-memory history; and bounded prompt selection that preserves the latest request. `config.env` loading and path derivation exist, but config-file creation, permission hardening, and a tracked service unit do not. The CLI can submit an Ask and print its response; a live model response has not been verified by this planning change. See [ARCHITECTURE.md](ARCHITECTURE.md).

**First vertical slice:** hotkey → popup → existing IPC → local LLM → visible response. Persistent memory, autonomous tools, voice, topic routing, and advanced context management are not prerequisites.

| Status for the first slice | Requirements |
| --- | --- |
| Implemented in source | Ask CLI, daemon IPC, local HTTP provider path, five-exchange working history, bounded prompt assembly |
| Partial or unverified | Config loading exists without file creation/permission hardening; mock HTTP provider test needs verification; live local-model response has not been checked here |
| To build for MVP 1 | Desktop entry point, popup input/answer/busy/error states, configurable Cinnamon shortcut, predictable dismiss/reopen behavior |
| Deferred from MVP 1 | SQLite, action execution, voice, topic routing, summaries, embeddings, environment observation and broad GUI architecture |

## MVP milestones

| Milestone | Build | Acceptance |
| --- | --- | --- |
| **MVP 1 — interactive desktop assistant** | Minimal popup, configurable X11/Cinnamon shortcut, text entry, existing daemon IPC, reply display, dismiss/reopen, basic busy and error states | Summon, ask, receive a local model answer, dismiss, and summon again; a follow-up uses the same daemon and working context |
| **MVP 2 — useful native actions** | Typed proposals for read-only system information, an approved website, and an approved desktop application; deterministic Rust validation and explicit confirmation for external launches or state changes | Propose, authorize when required, execute, and report a result; denial and malformed proposals cause no side effect |
| **MVP 3 — basic persistent memory** | SQLite `~/.config/dope-agent/memory.db`, successful-exchange transactions, recent-history restore, existing prompt budget, inspect and delete controls | A synthetic fact from a successful exchange is available after daemon restart, while the model prompt remains bounded |
| **MVP 4 — refine the experience** | Better popup usability, clear loading/error/cancellation states, policy-bound multi-step actions, permission-controlled active-app context, and measured responsiveness | Everyday Mint/X11 tasks remain usable; cancellation and failures are clear and resource use stays bounded |

Voice, speech synthesis, topic routing, summaries, semantic facts, embeddings, passive observation, other desktops, and release packaging follow measured need after these milestones. No model-generated shell execution is allowed at any stage. Model output can propose an action but cannot authorize it; Rust validates and executes a small typed set.

## MVP 1 implementation decisions

- Reuse `src/ipc.rs::request` and the existing `Request::Ask` / `Response` types. A desktop client belongs at the presentation boundary; the daemon remains the only conversation owner. Do not change the protocol for the first slice.
- Start with a small Rust desktop entry point and a temporary Zenity dialog if a two-dialog flow proves the summon → ask → answer interaction fastest. Zenity is installed on the current Mint/X11 workstation. Its process exit status can distinguish submit from dismiss. Its separate input and response windows and blocking process calls are UX limitations, so evaluate them against a small native GUI before committing to a toolkit. Do not build an overlay framework first.
- Register the shortcut through Cinnamon's user-configurable custom keyboard shortcut as the first X11 integration. Point it at the desktop entry point; do not install a global key listener or change desktop settings without an explicit exercise. The desktop client must handle repeated invocations without spawning confusing duplicate windows.
- Run the blocking IPC request off the UI thread if using a GUI event loop. A Zenity process prototype can show a busy indicator while a Rust worker waits for IPC. Display a useful connection/provider/oversize error and permit dismissal. The existing Ask client may wait up to 150 seconds; do not freeze the popup for that period.
- Keep the daemon running when the popup closes. This alone preserves the present five-exchange working context; restart persistence is MVP 3.

The minimum prerequisite is a reachable daemon and local model endpoint. The CLI path exists, but the actual model and desktop flow still need a live acceptance run. The IPC frame limit is 4096 bytes; oversized replies currently fail delivery, and a successful model exchange can already be stored in memory before that failure. A model call also holds the conversation mutex. These are known limitations to handle if they block realistic MVP 1 use, not reasons to build a new coordinator now.

## Locked local filesystem decision

Use one persistent per-user home at `~/.config/dope-agent/` for `config.env`, future `memory.db`, and optional `logs/`. The IPC socket and lock stay under `$XDG_RUNTIME_DIR`. This is independent of the current working directory. `AgentPaths` and `config.env` reading are implemented; database and log-directory creation are not. See [CONFIG.md](CONFIG.md) and [MEMORY.md](MEMORY.md).

## Development and evidence

Follow the feature-first [COURSE.md](COURSE.md). The learner writes feature code one small exercise at a time. Source review and targeted checks establish implementation behavior; a live model/desktop acceptance run is a separate gate. Keep failures visible and avoid turning optional infrastructure into a precondition for the popup.

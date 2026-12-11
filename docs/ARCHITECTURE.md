# System architecture

This document separates observed source behavior, the immediate desktop MVP, and later extensions. See [ROADMAP.md](ROADMAP.md) for milestone gates and [COURSE.md](COURSE.md) for learner exercises.

## Implemented source behavior

| File | Responsibility today |
| --- | --- |
| `src/main.rs`, `src/commands.rs` | CLI dispatch and output for `run`, `ask`, `ping`, `uptime`, `help`, `version` |
| `src/agent.rs` | Daemon loop, startup configuration, IPC polling and signal shutdown |
| `src/ipc.rs`, `src/protocol.rs` | JSON-over-Unix-socket request/response, bounded framing, one daemon lock, up to eight workers |
| `src/context/agent_context.rs`, `src/context/context_budget.rs` | Five recent successful exchanges in memory; estimated prompt budget; complete latest request |
| `src/inference/mod.rs`, `src/inference/request.rs`, `src/inference/provider.rs` | Shared conversation lock, chat-completion JSON, blocking local HTTP, response extraction |
| `src/config.rs` | Agent-home path derivation; optional `config.env` reading; defaults, validation and startup configuration |
| `src/logging.rs`, `Makefile` | Logging, build/verify, and locally installed user-service control targets |

`src/ipc.rs::request` already sends `Request::Ask` and receives a typed `Response`; `src/commands.rs` prints model text or an error. The daemon's working history survives separate CLI calls and client exit but is lost on daemon restart. It retains only five successful exchanges. Prompt selection adds the system message and complete latest user message, then newest consecutive pairs that fit a conservative estimate. That estimate is not a provider tokenizer guarantee.

Configuration is loaded once at daemon startup. The `~/.config/dope-agent/config.env` loader is implemented and a missing file uses defaults; file creation and permission hardening are not. `AgentPaths` reserves a future database path but no database exists in the program. Socket and lock remain under `$XDG_RUNTIME_DIR`. The source does not track a systemd unit.

The IPC frame cap is 4096 bytes in both directions. Model HTTP timeout is 120 seconds and Ask client read timeout is 150 seconds. Inference holds the conversation mutex across HTTP, serializing Ask calls. An oversized reply can fail IPC delivery after the exchange was appended to working history. The mock provider test in `src/inference/provider.rs` needs correction/verification: its expected answer differs from its fixture, and its fixed-size blocking read may hang. These are observed limits, not prerequisites to redesign the daemon before the first desktop slice.

## Immediate desktop MVP architecture

```text
Cinnamon custom shortcut
          |
    Rust desktop client ---- text entry / busy / answer / error
          |
 existing Request::Ask via Unix socket
          |
 existing daemon ---- bounded working context ---- local model endpoint
```

The desktop client is presentation only. Reuse the existing IPC request/response path; keep the daemon as conversation owner. Closing the client does not create a new conversation or reset the five-exchange working history. No chat selector is required. A temporary Zenity process flow is acceptable for the first visible slice; compare its separate windows and process lifetime against a minimal GUI before selecting a toolkit. The global shortcut should initially use Cinnamon's configurable custom-shortcut facility rather than adding a key-hook subsystem. Guard repeated summons so they do not create confusing duplicates.

The client must give a basic busy state and show IPC, provider and oversized-response errors. If it uses a GUI event loop, perform blocking IPC away from the UI thread and deliver the result back safely. A Zenity prototype can use process/window behavior appropriate to that tool. A reachable daemon and loaded local model are the only external runtime prerequisites for the full Ask acceptance check. Keep the current CLI runnable throughout.

## Subsequent MVP boundaries

**MVP 2 actions:** introduce a narrow typed proposal and Rust policy for read-only system information, an approved website, and an approved application. Require explicit confirmation for external launches or state changes. A model suggestion and an IPC request are untrusted data, never authorization. No arbitrary model-generated shell execution.

**MVP 3 persistence:** add SQLite at `~/.config/dope-agent/memory.db`, atomically save successful exchanges, load recent authorized history on startup, and expose inspect/delete controls. Keep bounded model context distinct from stored records. See [MEMORY.md](MEMORY.md) and [CONFIG.md](CONFIG.md).

**MVP 4 refinement:** improve loading, error and cancellation feedback, support practical policy-bound multi-step actions, and add opt-in active-app context. Observation is permissioned and off by default. If inference cannot be interrupted, cancellation must not claim that the provider stopped.

## Later extensions

Topic/episode routing, summaries, semantic facts, indexes, voice, idle consolidation, streaming, other desktops and a more elaborate turn coordinator remain optional follow-on work. Introduce modules, traits, dependencies and an async runtime only when a feature demonstrates a need. Avoid holding a database transaction or memory mutex across model calls when persistence is added. Keep interactive work responsive and background work bounded.

Run as the current user. Keep sensitive data local by default; do not record raw audio, screenshots, clipboard data, secrets or arbitrary files automatically. The persistent agent home and transient runtime socket are separate. Use restrictive file permissions and privacy-safe logs as those features are implemented. Verify source checks, live model behavior, desktop behavior and eventual packaging separately.

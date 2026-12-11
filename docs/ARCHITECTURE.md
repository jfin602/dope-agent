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

## Immediate desktop MVP architecture — Slint selected

```text
Cinnamon shortcut
        |
Rust desktop client (planned src/desktop/mod.rs)
        |
Slint UI (planned ui/assistant.slint) ---- X11/Cinnamon adapter (planned)
 input / busy / reply / error               | workspace Sticky
 frameless / drag / Pin                     | window placement as needed
        |
existing ipc::request(Request::Ask)
        |
existing daemon ---- bounded context ---- local model provider
```

Slint is the chosen desktop GUI toolkit, **not** a disposable dialog or webview. Slint owns rendering and the event loop; Rust owns callbacks, client lifecycle, existing IPC and narrow native window behavior. Planned additions `src/desktop/mod.rs`, `ui/assistant.slint`, `build.rs` and matching `slint`/`slint-build` dependencies are **not yet implemented**. The existing CLI and daemon stay intact.

The GUI hosts input and model responses in the same window; no mandatory chat selector. Hiding it does not reset daemon memory. Call blocking `ipc::request` on a worker instead of the Slint event-loop thread.

### Window behavior contract — Mint/Cinnamon/X11

| Requirement | Approach | Meaning |
| --- | --- | --- |
| Borderless custom popup | Slint `Window` with `no-frame` | No system title bar |
| Drag by header | Slint `WindowMoveArea` | Text field and buttons remain interactive |
| Corner placement | Slint Rust `Window::set_position()` plus screen/work-area calculation | X11-first; platform must allow positioning |
| Pin / unpin | Slint `always-on-top` | Above other windows, not necessarily every workspace |
| Sticky / unsticky | Thin X11/Cinnamon window-manager adapter | On all virtual workspaces, not necessarily on top |
| Dismiss / reopen | Cinnamon shortcut + single-instance client behavior | No daemon context reset |

Pin and Sticky are **independent** and both off by default. Never claim all-workspaces Sticky is a portable Slint property or promise programmatic positioning under Wayland. Verify on Cinnamon/X11 and isolate platform code from inference.

Docs: [Slint Window](https://docs.slint.dev/latest/docs/slint/reference/window/window/), [WindowMoveArea](https://docs.slint.dev/latest/docs/slint/reference/window/windowmovearea/), [Rust positioning](https://docs.slint.dev/latest/docs/rust/slint/struct.Window), [Slint Rust integration](https://docs.slint.dev/latest/docs/rust/slint/).

A reachable daemon and local model are required for live Ask. Keep existing CLI behavior, show provider/IPC/oversize errors, and never freeze the GUI while waiting on HTTP.

## Subsequent MVP boundaries

**MVP 2 actions:** introduce a narrow typed proposal and Rust policy for read-only system information, an approved website, and an approved application. Require explicit confirmation for external launches or state changes. A model suggestion and an IPC request are untrusted data, never authorization. No arbitrary model-generated shell execution.

**MVP 3 persistence:** add SQLite at `~/.config/dope-agent/memory.db`, atomically save successful exchanges, load recent authorized history on startup, and expose inspect/delete controls. Keep bounded model context distinct from stored records. See [MEMORY.md](MEMORY.md) and [CONFIG.md](CONFIG.md).

**MVP 4 refinement:** improve loading, error and cancellation feedback, support practical policy-bound multi-step actions, and add opt-in active-app context. Observation is permissioned and off by default. If inference cannot be interrupted, cancellation must not claim that the provider stopped.

## Later extensions

Topic/episode routing, summaries, semantic facts, indexes, voice, idle consolidation, streaming, other desktops and a more elaborate turn coordinator remain optional follow-on work. Introduce modules, traits, dependencies and an async runtime only when a feature demonstrates a need. Avoid holding a database transaction or memory mutex across model calls when persistence is added. Keep interactive work responsive and background work bounded.

Run as the current user. Keep sensitive data local by default; do not record raw audio, screenshots, clipboard data, secrets or arbitrary files automatically. The persistent agent home and transient runtime socket are separate. Use restrictive file permissions and privacy-safe logs as those features are implemented. Verify source checks, live model behavior, desktop behavior and eventual packaging separately.

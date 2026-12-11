# Dope Agent: MVP-first roadmap — Slint desktop UI

## Product goal and current baseline

Build one local-first assistant for Linux Mint/X11. A configurable global shortcut summons a small popup; the user types a request, sees a local model response, and can dismiss and reopen the popup without resetting the daemon's working conversation. The daemon owns conversation state. Clients are replaceable; there is no mandatory chat or session selector.

**Implemented in source:** the `run`, `ask`, `ping`, `uptime`, `help`, and `version` CLI commands; one daemon with JSON-over-Unix-socket IPC; blocking requests to a configured local chat-completion endpoint; a five-exchange in-memory history; and bounded prompt selection that preserves the latest request. `config.env` loading and path derivation exist, but config-file creation, permission hardening, and a tracked service unit do not. The CLI can submit an Ask and print its response; a live model response has not been verified by this planning change. See [ARCHITECTURE.md](ARCHITECTURE.md).

**UI decision:** Slint is selected for the real desktop interface from the first lesson; do not build a disposable Zenity dialog first. The .slint layer renders the GUI, Rust handles window logic/IPC, and the existing daemon handles inference. See [Slint's Rust integration guide](https://docs.slint.dev/latest/docs/rust/slint/).

**First functional vertical slice:** Slint popup → existing IPC → local LLM → visible response in the same window. Add global hotkey and advanced window controls in subsequent small lessons. Persistent memory, actions, voice and topic routing are not prerequisites.

| Status for the first slice | Requirements |
| --- | --- |
| Implemented in source | Ask CLI, daemon IPC, local HTTP provider path, five-exchange working history, bounded prompt assembly |
| Partial or unverified | Config loading exists without file creation/permission hardening; mock HTTP provider test needs verification; live local-model response has not been checked here |
| To build for MVP 1 | Slint client, frameless movable popup, corner placement, independent Pin and Sticky toggles, in-window input/reply/busy/error states, Cinnamon shortcut, predictable dismiss/reopen behavior |
| Deferred from MVP 1 | SQLite, action execution, voice, topic routing, summaries, embeddings, environment observation and speculative GUI frameworks |

## MVP milestones

| Milestone | Build | Acceptance |
| --- | --- | --- |
| **MVP 1 — interactive desktop assistant** | Slint frameless popup, corner placement and drag handle, independent always-on-top Pin and workspace-sticky toggles (X11/Cinnamon-specific for Sticky), Cinnamon shortcut, text entry, daemon IPC, in-window reply, dismiss/reopen, busy/error states | Summon, ask, see a response in the Slint window, dismiss/reopen retaining daemon context; verify corner/drag and independent Pin/Sticky behavior on Mint/Cinnamon/X11 |
| **MVP 2 — useful native actions** | Typed proposals for read-only system information, an approved website, and an approved desktop application; deterministic Rust validation and explicit confirmation for external launches or state changes | Propose, authorize when required, execute, and report a result; denial and malformed proposals cause no side effect |
| **MVP 3 — basic persistent memory** | SQLite `~/.config/dope-agent/memory.db`, successful-exchange transactions, recent-history restore, existing prompt budget, inspect and delete controls | A synthetic fact from a successful exchange is available after daemon restart, while the model prompt remains bounded |
| **MVP 4 — refine the experience** | Better popup usability, clear loading/error/cancellation states, policy-bound multi-step actions, permission-controlled active-app context, and measured responsiveness | Everyday Mint/X11 tasks remain usable; cancellation and failures are clear and resource use stays bounded |

Voice, speech synthesis, topic routing, summaries, semantic facts, embeddings, passive observation, other desktops, and release packaging follow measured need after these milestones. No model-generated shell execution is allowed at any stage. Model output can propose an action but cannot authorize it; Rust validates and executes a small typed set.

## MVP 1 implementation decisions — Slint is locked

- **Toolkit:** Slint, not Zenity. Planned first-lesson structure: `src/desktop/mod.rs` (Rust client/window behavior), `ui/assistant.slint` (presentation), `build.rs` (Slint compile step), and matched `slint` and `slint-build` dependencies in `Cargo.toml`. Nothing is added until MVP 1.1, which the learner implements. Keep the existing CLI, daemon and IPC.
- **Single custom popup:** small frameless window, text entry and response in the same UI, no chat selector. Slint `no-frame` removes the system frame and `WindowMoveArea` provides a draggable custom header. Default launch is near a corner of the active monitor's usable area where supported; later remember window position and size.
- **Independent Pin and Sticky:** Pin = `always-on-top` above other windows; Sticky = visible on every virtual workspace. Pin uses Slint's window property with window-manager support. Sticky requires a small **X11/Cinnamon-specific adapter**; Slint has no cross-platform sticky property. The two toggles must work independently and default to off. Neither means persistent memory or a separate chat.
- **Target platform:** Mint/Cinnamon/X11 first. Rust's Slint `Window::set_position()` supports programmatic placement where the platform allows; do not promise the same behavior on Wayland. Verify drag, Pin, and Sticky behavior on the actual X11 desktop rather than assuming X11 window-manager hints always work.
- **IPC:** reuse `src/ipc.rs::request`, `Request::Ask` and `Response`. The daemon alone owns conversation context; hiding or closing the popup must not clear it. No protocol redesign for the first desktop slice.
- **Activation:** begin with `cargo run -- desktop`, then use Cinnamon's custom shortcut. A second invocation must activate the existing window or otherwise have explicitly defined single-instance behavior, without duplicate popups.
- **Responsiveness:** block-free Slint UI event loop. Run the existing synchronous IPC Ask on a worker thread, then deliver the result through a UI-safe mechanism; surface busy/connection/provider/oversize errors. Ask can wait up to 150 seconds.
- **Build order:** render a Slint window; connect Ask and response; add frame/drag/corner/Pin; wire hotkey; implement/verify workspace Sticky; polish busy and dismissal. Keep each lesson runnable and valuable.

Reference docs: [Window properties](https://docs.slint.dev/latest/docs/slint/reference/window/window/), [WindowMoveArea](https://docs.slint.dev/latest/docs/slint/reference/window/windowmovearea/), [Rust window positioning](https://docs.slint.dev/latest/docs/rust/slint/struct.Window).

The CLI-to-provider path exists but needs a live acceptance check. Existing IPC frames are capped at 4096 bytes and inference holds the conversation mutex during HTTP; fix either only if it blocks ordinary MVP usage.

## Locked local filesystem decision

Use one persistent per-user home at `~/.config/dope-agent/` for `config.env`, future `memory.db`, and optional `logs/`. The IPC socket and lock stay under `$XDG_RUNTIME_DIR`. This is independent of the current working directory. `AgentPaths` and `config.env` reading are implemented; database and log-directory creation are not. See [CONFIG.md](CONFIG.md) and [MEMORY.md](MEMORY.md).

## Development and evidence

Follow the feature-first [COURSE.md](COURSE.md). The learner writes feature code one small exercise at a time. Source review and targeted checks establish implementation behavior; a live model/desktop acceptance run is a separate gate. Keep failures visible and avoid turning optional infrastructure into a precondition for the popup.

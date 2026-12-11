# Dope Agent: MVP-first roadmap — Slint desktop UI

## Product goal and current baseline

Build one local-first assistant for Linux Mint/X11. A configurable global shortcut summons a small popup; the user types a request, sees a local model response, and can dismiss and reopen the popup without resetting the daemon's working conversation. The daemon owns conversation state. Clients are replaceable; there is no mandatory chat or session selector.

**Implemented in source:** the `run`, `ask`, `ping`, `uptime`, `help`, `version`, and `desktop` commands; one daemon with JSON-over-Unix-socket IPC; blocking requests to a configured local chat-completion endpoint; a five-exchange in-memory history; and bounded prompt selection that preserves the latest request. `config.env` loading and path derivation exist, but config-file creation, permission hardening, and a tracked service unit do not. The user has an installed desktop executable and Cinnamon shortcut; this pass has not installed its new source build. See [ARCHITECTURE.md](ARCHITECTURE.md).

**UI decision:** Slint is selected for the real desktop interface from the first lesson; do not build a disposable Zenity dialog first. The .slint layer renders the GUI, Rust handles window logic/IPC, and the existing daemon handles inference. See [Slint's Rust integration guide](https://docs.slint.dev/latest/docs/rust/slint/).

**First functional vertical slice:** Slint popup → existing IPC → local LLM → visible response in the same window. The window controls and activation path are implemented; full live model and installed-desktop acceptance is still open. Persistent memory, actions, voice and topic routing follow later milestones.

| Status for the first slice | Requirements |
| --- | --- |
| Implemented in source | Ask CLI, daemon IPC, local HTTP provider path, five-exchange working history, bounded prompt assembly, Slint desktop Ask/reply/error states, borderless drag header, Pin, X11 Sticky, one-time bottom-left placement, close-to-hide and single-instance activation |
| Verified by automated checks | Formatting, all-target compile, strict Clippy, and 31 tests passed in the MVP 1 completion pass; the mock provider test now passes |
| Verified on Cinnamon/X11 in this source build | Corner placement, header drag, independent Pin/Sticky X11 states, visible Sticky window on Workspace 2, normal workspace behavior after disabling Sticky, and hide/reopen of the same desktop process with Pin/Sticky restored |
| Still awaiting acceptance | A live local-model response in this desktop build, slow-request and failure interactions, installed-binary requalification, and the user's actual Cinnamon shortcut with this build |
| Deferred from MVP 1 | SQLite, action execution, voice, topic routing, summaries, embeddings, environment observation and speculative GUI frameworks |

## MVP milestones

| Milestone | Build | Acceptance |
| --- | --- | --- |
| **MVP 1 — interactive desktop assistant** | Slint frameless popup, corner placement and drag handle, independent always-on-top Pin and workspace-sticky toggles (X11/Cinnamon-specific for Sticky), Cinnamon shortcut, text entry, daemon IPC, in-window reply, dismiss/reopen, busy/error states | Summon, ask, see a response in the Slint window, dismiss/reopen retaining daemon context; verify corner/drag and independent Pin/Sticky behavior on Mint/Cinnamon/X11 |
| **MVP 2 — Rust-native Pi-style tool agent** | Structured tool calls/results, a bounded model → tool → model loop, a real authorized `read` tool, then `inspect`, `open` and `write` under Rust policy | Given an explicitly authorized project README, the model requests `read`; Rust returns actual bounded file contents; the model answers accurately. Unauthorized calls fail closed and approved actions report observed results. |
| **MVP 3 — basic persistent memory** | SQLite `~/.config/dope-agent/memory.db`, successful-exchange transactions, recent-history restore, existing prompt budget, inspect and delete controls | A synthetic fact from a successful exchange is available after daemon restart, while the model prompt remains bounded |
| **MVP 4 — refine the experience** | Better popup usability, clear loading/error/cancellation states, policy-bound multi-step actions, permission-controlled active-app context, and measured responsiveness | Everyday Mint/X11 tasks remain usable; cancellation and failures are clear and resource use stays bounded |

Voice, speech synthesis, topic routing, summaries, semantic facts, embeddings, passive observation, other desktops, and release packaging follow measured need after these milestones. No unrestricted model-generated shell execution in the default assistant. A future separately enabled coding mode is an open decision, not an MVP 2 commitment. Model output may propose tools, but Rust checks scopes/permissions and approves side effects. [TOOLS.md](TOOLS.md) is authoritative.

## MVP 1 implementation decisions — Slint is locked

- **Toolkit:** Slint, not Zenity. The desktop client is in `src/desktop/mod.rs`, presentation in `ui/assistant.slint`, and Slint compile step in `build.rs`. Keep the existing CLI, daemon and IPC.
- **Single custom popup:** small frameless window, text entry and response in the same UI, no chat selector. Slint `no-frame` removes the system frame and `WindowMoveArea` provides a draggable custom header. On X11, default launch is flush with the bottom-left corner of the pointer monitor's usable area; later remember window position and size.
- **Independent Pin and Sticky:** Pin = `always-on-top` above other windows; Sticky = visible on every virtual workspace. Pin uses Slint's window property with window-manager support. Sticky requires a small **X11/Cinnamon-specific adapter**; Slint has no cross-platform sticky property. The two toggles must work independently and default to off. Neither means persistent memory or a separate chat.
- **Target platform:** Mint/Cinnamon/X11 first. Rust's Slint `Window::set_position()` supports programmatic placement where the platform allows; do not promise the same behavior on Wayland. Verify drag, Pin, and Sticky behavior on the actual X11 desktop rather than assuming X11 window-manager hints always work.
- **IPC:** reuse `src/ipc.rs::request`, `Request::Ask` and `Response`. The daemon alone owns conversation context; hiding or closing the popup must not clear it. No protocol redesign for the first desktop slice.
- **Activation:** an existing Cinnamon custom shortcut runs `dope-agent desktop`; a second invocation toggles the existing process through its activation socket. Installing a new executable does not replace that running desktop process.
- **Responsiveness:** block-free Slint UI event loop. Run the existing synchronous IPC Ask on a worker thread, then deliver the result through a UI-safe mechanism; surface busy/connection/provider/oversize errors. Ask can wait up to 150 seconds.
- **Build order:** MVP 1 source features are present. Finish the remaining live and installed-desktop acceptance separately. Start manual MVP 2.1 with **structured provider tool-call parsing**, not a standalone CPU/system-information action. MVP 1 acceptance does not block MVP 2 learning.

Reference docs: [Window properties](https://docs.slint.dev/latest/docs/slint/reference/window/window/), [WindowMoveArea](https://docs.slint.dev/latest/docs/slint/reference/window/windowmovearea/), [Rust window positioning](https://docs.slint.dev/latest/docs/rust/slint/struct.Window).

The CLI-to-provider path exists but needs a live acceptance check. Existing IPC frames are capped at 4096 bytes and inference holds the conversation mutex during HTTP; fix either only if it blocks ordinary MVP usage.

## MVP 2 — small Rust-native tool loop (planned)

- **Model-facing tools:** planned `read`, `inspect`, `open` and `write`. Expose only relevant enabled tool schemas and keep their parameters concise. Internal Rust helpers need not be separate model tools. Begin with the real `read` feature.
- **Protocol:** OpenAI-compatible `tools` definitions, assistant `tool_calls` with IDs and JSON argument strings, and matching `role: "tool"` responses. Never scrape command syntax from free-form assistant text.
- **Cycle:** within an Ask, build budgeted context, request a model response, validate calls and grants, run permitted operations sequentially, append compact matched results *to the current turn*, and repeat until a final text response or explicit limit/error. Keep historical working context as bounded user/final-answer pairs.
- **Limits:** proposed first defaults are four tool rounds and eight calls per request, plus bounded tool output and budget accounting for schema bytes, calls, results and reserved output. These are design values, not implemented config. No silent truncation of required call/result messages.
- **Permissions:** a model-proposed file path does not grant read permission. First `read` requires an explicit file selection/grant. `open` and `write` require explicit, scoped user confirmation; approval cannot come from the model itself. No arbitrary shell tool.
- **Course order:** 2.1 parse structured provider responses; 2.2 real authorized `read`; 2.3 bounded read-enabled loop; 2.4 `inspect`; 2.5 `open` and `write` with approval; 2.6 multi-tool qualification.
- **Ownership:** keep `Request::Ask`, Slint, daemon and config intact. Address the history mutex held during HTTP before long-running tool rounds or approval waits; use a minimal turn-ownership mechanism, not an async framework.

See [TOOLS.md](TOOLS.md) for the canonical model/tool contract and [COURSE.md](COURSE.md) for hands-on lessons.

## Locked local filesystem decision

Use one persistent per-user home at `~/.config/dope-agent/` for `config.env`, future `memory.db`, and optional `logs/`. The IPC socket and lock stay under `$XDG_RUNTIME_DIR`. This is independent of the current working directory. `AgentPaths` and `config.env` reading are implemented; database and log-directory creation are not. See [CONFIG.md](CONFIG.md) and [MEMORY.md](MEMORY.md).

## Development and evidence

Follow the feature-first [COURSE.md](COURSE.md). The learner writes feature code one small exercise at a time. Source review and targeted checks establish implementation behavior; a live model/desktop acceptance run is a separate gate. Keep failures visible and avoid turning optional infrastructure into a precondition for the popup.

# Dope Agent: voice-first MVP roadmap

## Product goal and current baseline

Build one local-first, general-purpose personal assistant for Linux Mint/Cinnamon/X11, not a coding agent. [Voice, Memory, Speed and Accuracy](PRINCIPLES.md) are the core product. A global shortcut summons the same persistent assistant for spoken interaction; text and the current Slint popup remain useful fallbacks. The final planned main presentation is a configurable animated pet with an independent full settings window. The daemon owns conversation state. Clients are replaceable; there is no mandatory chat or session selector. A perpetual daemon does not imply a perpetually recording microphone.

**Implemented in source:** the `run`, `ask`, `ask --file`, `memory list/delete`, `ping`, `uptime`, `help`, `version`, and `desktop` commands; one daemon with JSON-over-Unix-socket IPC; blocking requests to a configured local chat-completion endpoint; a five-exchange in-memory history; and bounded prompt selection that preserves the latest request. A selected-file command requires a successful authorized `read` before accepting a model answer; `inspect`, `open` and `write` are also implemented in source. `config.env` loading and path derivation exist, but config-file creation and a tracked service unit do not; the IPC socket is mode 0600 and checks the same-user peer. The user has an installed desktop executable and Cinnamon shortcut; this pass has not installed its new source build. See [ARCHITECTURE.md](ARCHITECTURE.md).

**UI decision:** Slint is selected for the real desktop interface from the first lesson; do not build a disposable Zenity dialog first. The .slint layer renders the GUI, Rust handles window logic/IPC, and the existing daemon handles inference. See [Slint's Rust integration guide](https://docs.slint.dev/latest/docs/rust/slint/).

**First functional vertical slice:** Slint popup → existing IPC → local LLM → visible response in the same window. The window controls and activation path are implemented; full live model and installed-desktop acceptance is still open. MVP 3 opt-in SQLite writes, bounded restart recall and user-controlled inspection/deletion are present; MVP 4 P1–P6 source now has configurable local speech, push-to-talk, shared voice/text Ask, bounded answer-only streaming playback, exact-turn cooperative cancellation and an optional X11 hold/release hotkey. P4/P5 isolated source-built gates passed; provider backend stop is not independently guaranteed after transport abort. P6's native and device evidence is recorded separately; full product qualification remains P7. Topic routing follows in MVP 5. Controlled actions are now in the source.

| Status for the first slice | Requirements |
| --- | --- |
| Implemented in source | Ask CLI, daemon IPC, local HTTP provider path, five-exchange working history, bounded prompt assembly, Slint desktop Ask/reply/error states, borderless drag header, Pin, X11 Sticky, one-time bottom-left placement, close-to-hide and single-instance activation |
| Verified by automated checks | Formatting, all-target compile, strict Clippy, and 31 tests passed in the MVP 1 completion pass; the mock provider test now passes |
| Verified on Cinnamon/X11 in this source build | Corner placement, header drag, independent Pin/Sticky X11 states, visible Sticky window on Workspace 2, normal workspace behavior after disabling Sticky, and hide/reopen of the same desktop process with Pin/Sticky restored |
| Still awaiting acceptance | A live local-model response in this desktop build, slow-request and failure interactions, installed-binary requalification, and the user's actual Cinnamon shortcut with this build |
| Deferred from MVP 1 | Voice, topic routing, summaries, embeddings, environment observation and speculative GUI frameworks; memory controls were added in MVP 3 |

## MVP milestones

| Milestone | Build | Acceptance |
| --- | --- | --- |
| **MVP 1 — interactive desktop assistant** | Slint frameless popup, corner placement and drag handle, independent always-on-top Pin and workspace-sticky toggles (X11/Cinnamon-specific for Sticky), Cinnamon shortcut, text entry, daemon IPC, in-window reply, dismiss/reopen, busy/error states | Summon, ask, see a response in the Slint window, dismiss/reopen retaining daemon context; verify corner/drag and independent Pin/Sticky behavior on Mint/Cinnamon/X11 |
| **MVP 2 — Rust-native Pi-style tool agent** | Structured tool calls/results, a bounded model → tool → model loop, a real authorized `read` tool, then `inspect`, `open` and `write` under Rust policy | Given an explicitly authorized project README, the model requests `read`; Rust returns actual bounded file contents; the model answers accurately. Unauthorized calls fail closed and approved actions report observed results. |
| **MVP 3 — basic persistent memory** | SQLite `~/.config/dope-agent/memory.db`, successful-exchange transactions, recent-history restore, existing prompt budget, inspect and delete controls | A synthetic fact from a successful exchange is available after daemon restart, while the model prompt remains bounded |
| **MVP 4 — voice experience** | Configurable local Moonshine STT and Pocket TTS, push-to-talk, shared Ask path, streaming eligible answer phrases, exact-turn cancellation and hotkey integration | Real microphone-to-speaker interactions on Mint/X11; text fallback, no microphone outside capture, measured warm/cold latency and safe interruption; [VOICE.md](VOICE.md) |
| **MVP 5 — intelligent memory** | Safe schema migration, FTS5, ranked retrieval, temporal queries, topics, provenance, corrections, retention, bounded consolidation and authorized document indexing | Old relevant facts retrieved, corrected/deleted facts absent, unrelated evidence excluded, restart and privacy fixtures pass |
| **MVP 6 — assistant qualification** | Repeatable general-assistant benchmark: recognition, voice latency, grounded answers, recall, reliability, tools and resource use | Report reproducible accuracy and latency distributions with explicit failures; real everyday assistant tasks |
| **MVP 7 — animated desktop companion (planned)** | One animated first-party creature; verified voice/turn states; persistent, hotkey-only and background-only modes; separate full settings GUI | Pet accurately reflects activity; source/native Mint/X11 transparency, input, focus, multi-monitor and Pin/Sticky checks; hotkey and approvals; daemon survives UI dismissal; idle/active cost measured; [COMPANIONS.md](COMPANIONS.md) |
| **MVP 8 — companion packs and customization (planned)** | Declarative versioned local packs; multiple default companions; validator, preview, install/switch/remove, creator prompt kits | Offline custom packs work without recompiling; unsafe, invalid and excessive assets rejected with safe fallback |
| **MVP 9 — community sharing (planned)** | jfin.dev companion gallery, author preview/upload, versioned downloads, licensing, moderation and reporting | Explicit user publishing/install, integrity and local validation, removal and offline operation qualified |

The former MVP 7 computer/environment awareness and additional computer automation move to optional later work; having a pet does not mean continuous observation. Wake words, always-listening/full-duplex audio, embeddings without demonstrated benefit, other desktops and release packaging remain deferred. No unrestricted model-generated shell execution or coding-agent expansion. Model output may propose tools, but Rust checks scopes/permissions and approves side effects. [TOOLS.md](TOOLS.md) is authoritative.

## Companion sequence and scope — future work only

MVP 4's [seven voice prompts](tasks/mvp4/README.md) remain unchanged: actual microphone, inference, TTS, interruption and turn identity are prerequisites, not dependent on a pet. MVP 5 builds indexed memory and MVP 6 qualifies usefulness. **MVP 7** then adds a lightweight animated pet linked to verified voice/agent states, while preserving the existing popup as a full GUI and keeping the daemon independently usable. Slint stays locked; alpha windows, click-through, focus, workspace behavior, Pin/Sticky, monitors and rendering overhead need a dedicated Mint/Cinnamon/X11 qualification.

**MVP 8** defines safe versioned packs and local authoring/preview/install, including several bundled creatures and reusable image generation prompt kits. **MVP 9** adds optional jfin.dev upload/discovery/download only with content rights, moderation, validation, integrity and offline fallback. Do not mark any of these new gates passed or expand the voice stack. [COMPANIONS.md](COMPANIONS.md) defines the future contract.

## MVP 1 implementation decisions — Slint is locked

- **Toolkit:** Slint, not Zenity. The desktop client is in `src/desktop/mod.rs`, presentation in `ui/assistant.slint`, and Slint compile step in `build.rs`. Keep the existing CLI, daemon and IPC.
- **Single custom popup:** small frameless window, text entry and response in the same UI, no chat selector. Slint `no-frame` removes the system frame and `WindowMoveArea` provides a draggable custom header. On X11, default launch is flush with the bottom-left corner of the pointer monitor's usable area; later remember window position and size.
- **Independent Pin and Sticky:** Pin = `always-on-top` above other windows; Sticky = visible on every virtual workspace. Pin uses Slint's window property with window-manager support. Sticky requires a small **X11/Cinnamon-specific adapter**; Slint has no cross-platform sticky property. The two toggles must work independently and default to off. Neither means persistent memory or a separate chat.
- **Target platform:** Mint/Cinnamon/X11 first. Rust's Slint `Window::set_position()` supports programmatic placement where the platform allows; do not promise the same behavior on Wayland. Verify drag, Pin, and Sticky behavior on the actual X11 desktop rather than assuming X11 window-manager hints always work.
- **IPC:** reuse `src/ipc.rs::request`, `Request::Ask` and `Response`. The daemon alone owns conversation context; hiding or closing the popup must not clear it. No protocol redesign for the first desktop slice.
- **Activation:** an existing Cinnamon custom shortcut runs `dope-agent desktop`; a second invocation toggles the existing process through its activation socket. Installing a new executable does not replace that running desktop process.
- **Responsiveness:** block-free Slint UI event loop. Run the existing synchronous IPC Ask on a worker thread, then deliver the result through a UI-safe mechanism; surface busy/connection/provider/oversize errors. Ask can wait up to 150 seconds.
- **Build order:** MVP 1 source features are present. Finish the remaining live and installed-desktop acceptance separately. MVP 2 source work and MVP 3 persistence, restore and inspect/delete stages were explicitly authorized. The next hands-on learner checkpoint is MVP 4.1. Earlier live/installed qualification gaps remain visible.

Reference docs: [Window properties](https://docs.slint.dev/latest/docs/slint/reference/window/window/), [WindowMoveArea](https://docs.slint.dev/latest/docs/slint/reference/window/windowmovearea/), [Rust window positioning](https://docs.slint.dev/latest/docs/rust/slint/struct.Window).

The CLI-to-provider path exists. Existing IPC frames are capped at 4096 bytes; a separate turn lock orders requests while the conversation mutex is released during HTTP.

## MVP 2 — small Rust-native tool loop (implemented in source)

- **Model-facing tools:** `read` returns a bounded UTF-8 prefix of a selected regular file; `inspect` reports OS, memory, CPU load, root disk, uptime and visible process count; `open` proposes validated websites or installed applications; `write` proposes text at one selected `.txt`/`.md` path. Slint path fields and CLI options supply per-turn selections.
- **Protocol:** OpenAI-compatible structured calls with unique IDs, plus a Gemma 4 native-text call fallback, typed argument preflight for a complete batch, sequential dispatch, matched bounded results and another model call until final text. Ordinary text-only chat remains available.
- **Limits:** four tool rounds, eight calls, 64 KiB provider reply, 8192-byte argument string/result, 4096-byte read prefix, 2048-byte write content and a conservative full-request budget check. Complete call/result pairs stay transient; previous tool-backed answers are omitted from later tool-enabled turns.
- **Permissions:** selected paths come from an authenticated same-user IPC client, never from model text. `open` and `write` require precise one-use approval with a 60-second expiry. No arbitrary shell tool.
- **Evidence:** all-target source checks and 60 tests passed. An isolated live LM Studio run completed selected README read and system inspection, denied a write without a file, and approved a temporary note whose bytes were verified. Approved launch and post-fix repeated graphical turns remain unqualified; source-build Slint path entry and write approval/denial were exercised on Cinnamon/X11; the installed daemon has not been replaced. See [TOOLS.md](TOOLS.md).
- **Next course phase:** MVP 4.1 verifies voice runtime connectivity and configuration; see [VOICE.md](VOICE.md) and [tasks/mvp4](tasks/mvp4/README.md). MVP 3 memory controls are user-initiated IPC operations, separate from the four model-facing tools.

## MVP 3 qualification (2026-12-12)

The source-built daemon saved two synthetic complete exchanges in an isolated home; the CLI listed bounded previews, denied non-interactive deletion, accepted a one-use terminal confirmation, removed the selected pair from the next provider prompt, and kept it absent after daemon restart. Mock-provider capture verified exact prompt contents. A separate isolated Ask reached the loaded LM Studio Gemma 4 model and created a saved row. On Mint/Cinnamon/X11, the source-built Slint popup displayed a saved preview, cancellation preserved it, and confirmed deletion removed it from the view and database. Automated tests cover ordering, prompt budgeting, transaction rollback, tool-backed flags and existing action behavior. This meets MVP 3's basic persistence/restore/delete gate. The installed desktop/service, actual shortcut and live-model recall after restart remain unqualified.

## Locked local filesystem decision

Use one persistent per-user home at `~/.config/dope-agent/` for `config.env`, opt-in `memory.db`, and optional `logs/`. The IPC socket and lock stay under `$XDG_RUNTIME_DIR`. This is independent of the current working directory. `AgentPaths` and `config.env` reading are implemented; the database/application directory is created only on memory opt-in, and the log directory is not created. See [CONFIG.md](CONFIG.md) and [MEMORY.md](MEMORY.md).

## Development and evidence

Follow the feature-first [COURSE.md](COURSE.md) and [companion specification](COMPANIONS.md). The learner writes feature code one small exercise at a time. Source review and targeted checks establish implementation behavior; a live model/desktop acceptance run is a separate gate. Keep failures visible and avoid turning optional infrastructure into a precondition for the popup.

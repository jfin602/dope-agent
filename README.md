# Dope Agent

A local-first, general-purpose Linux computer assistant written in Rust, and a hands-on course in building it yourself.

**Regression recovery, 2026-12-31:** [Desktop answer presentation](docs/ARCHITECTURE.md#desktop-answer-presentation-contract) and [curated context documents](docs/MEMORY.md#later-idle-consolidation) are required behaviors. The merged source contains the pending Markdown answer renderer and source-backed project fact refresh. Neither the running installed popup's Markdown behavior nor the logical `PROJECT.md` and General `MEMORY.md` curation gate is qualified. Keep source, installed and live-model evidence separate. See the [pre-merge inventory and recovery gate](docs/tasks/regression-recovery-2026-12-31.md).

The first target is a Linux Mint/Cinnamon/X11 desktop assistant built with **Slint + Rust**. It has a frameless popup, text requests and replies, a drag header, bottom-left placement, independent Pin and Sticky controls, and a single-instance toggle activation socket. A quick tap of a configured X11 voice key shows the window or hides it when focused; a hold of at least 300 ms starts capture, and release finalizes speech. A bounded Rust-native tool loop supports read, inspect, open and write; Saved General memory is on for new profiles and can be turned off; inspect/delete controls remain available. Managed local speech and an offline package are present; full physical voice qualification remains open. A unified SQLite context engine and permissioned desktop grounding are integrated in source. Native project flows and the owner-installed core path passed their separate checks; live model, screen-grounding and full voice acceptance remain open. **Voice, Memory, Speed and Accuracy** are the core product. This is a general-purpose personal assistant, not a coding agent. The merged `main` source has [user-controlled chats and exportable transcripts](docs/CHATS.md); source and disposable UI checks are distinct from the current installed service.

## Selected architecture — unified context (integrated source)

The `main` source uses one SQLite-backed document-relational context engine implementation as its sole memory authority across text, voice, desktop observations, working context, episodes and knowledge. With General persistence disabled, the same engine uses in-memory SQLite; private turns are isolated. A configurable local multimodal reasoning model (Gemma 4 is the initial target) interprets meaningful screen changes only with explicit permission, and interactive questions take priority over bounded background observation and consolidation. Raw screenshots and audio are not durable memory by default. See [context contract](docs/CONTEXT.md), [memory contract](docs/MEMORY.md) and [MVP 5 implementation prompts](docs/tasks/mvp5/README.md). The shared engine and v1 migration are integrated in `main`. The owner-installed General store migrated from v8 to v10 with its existing documents preserved; live-model and screen-grounding qualification remain open.

**Chat and transcript source phase:** General and each project have named chats inside their existing SQLite brain. New Chat starts fresh conversational context; same-brain saved memory is separately controllable per chat. The Slint window and CLI manage chats and preview bounded Markdown export for Idea Miner. The [contract](docs/CHATS.md), [stack](docs/tasks/chats/README.md) and [qualification receipts](docs/tasks/chats/qualification/) describe source and disposable checks. The owner profile, installed service, live model and physical voice have not been qualified for this phase.

**Live turn presentation, source qualified:** The Slint turn view groups the request, timestamp, collapsible Working section and answer. Bounded, checked activity appears above the answer; verified completion collapses Working to Finished with measured elapsed time. Details remain in desktop RAM for the open session, while saved chats and Markdown exports retain completed user/answer pairs. [The receipts](docs/tasks/live-turn-presentation/qualification/) cover source, fixture and limited disposable Slint component checks. Interactive native, loaded-model, physical voice, owner-profile and installed-service acceptance remain open. See [the contract](docs/CHATS.md#live-turn-presentation--source-and-fixture-qualified).

**Recent chat and project behavior:** The composer shows loaded LM Studio models in server order, keeping a still-loaded choice or selecting the first loaded model. A confirmed project's bounded file tools remain available on every normal model turn, and its active chat carries eligible completed file-tool answers into follow-ups without replaying raw tool payloads. The turn view uses an orange user bubble, collapsible work details and an answer footer with the existing live speaker action. See the [project contract](docs/PROJECTS.md#current-turn-and-model-contract) and [chat regression checks](docs/CHATS.md#regression-checks-for-current-turns). These source contracts still need separate loaded-model and full native interaction checks.

## Projects and automatic Mentor Mode (in progress)

The [Mentor online research plan](docs/tasks/mentor-mode/google-ai-overview-tool.md) selects Playwright Core with Chrome Headless Shell as the lean browser bundle for a future permitted source. Google's Search robots instructions block the proposed automated AI Overview route. No browser or research tool is included in this build.

A **Projects** button in the top header opens an in-window project selection page where you can register an existing working directory or create a new project. Selecting a project automatically activates a learner-first **Mentor Mode** and replaces the header's "Dope Agent" title with the selected project name. Returning to General Assistant restores normal behavior. Each project gets a **separate physical SQLite `memory.db`** under `~/.config/dope-agent/projects/<stable-id>/`, isolated from all other projects and the existing general `~/.config/dope-agent/memory.db`. All brains use the same unified context-engine implementation; there is no automatic cross-project recall.

Desktop buttons show their names on hover, including disabled controls.

A selected project's root is the authorized scope for bounded file reads. Its list/read tools stay available on every project model turn after confirmation, and completed file-tool answers remain in that project's chat as user/final-answer pairs for follow-ups; raw tool results stay temporary. In the merged source, confirmed selection also makes Terminal Diagnostics ready when its read-only, offline OS sandbox passes preflight; each exact Git/Cargo command still needs one-use approval. If preflight fails, file reads remain available and terminal status explains why diagnostics are unavailable. The `project docs` map reports eligible paths and coverage; a lower-priority pass can use at most four configured-model requests to store concise, unverified facts linked to complete source revisions in that project's brain. Changed files retire old facts before Ask recall; selected Ask cites the current relative path and observation time. Projects and Memory show docs, refresh state, source attribution and scoped inspect/correct/forget controls; CLI also exposes `project knowledge` and `project refresh`. Source, local sandbox and disposable native checks are recorded in the [follow-up qualification](docs/tasks/mentor-mode/project-knowledge/qualification/06-integrated.md); exact-model quality and current installed behavior remain open. Curated logical `PROJECT.md` and `MEMORY.md` documents remain [follow-up work](docs/tasks/mentor-mode/project-knowledge/07-curated-context.md). Selection grants no screen capture or always-on audio. The learner's MVP 4.1 checkpoint is unchanged.

## Long-term experience: animated desktop companions (planned)

The intended main desktop interface is an expressive **customizable animated creature**, visible persistently or only on a configurable hotkey, with a background-only mode too. Real listening, thinking, speaking and failure events drive its animation. The current popup will remain accessible as a full **Slint settings/management window** for text, models, memory, action approvals, diagnostics and tasks needing a GUI. Closing either UI never shuts down the Rust daemon or clears context.

Future **Companion Packs** will let users replace appearance and animations, choose built-in creatures, and generate their own sprites using supplied prompt kits. Users may eventually share validated packs on **jfin.dev**. None of the overlay, pack loader, prompt kits or community gallery is implemented today. See [Companion specification](docs/COMPANIONS.md) and [roadmap](docs/ROADMAP.md).

## Current state

The source has a CLI, long-running daemon, JSON-over-Unix-socket IPC, bounded worker threads, structured logging, blocking typed chat and opt-in streamed voice inference, and a Slint desktop client. The desktop has Ask/reply/error states, path fields for per-turn file selection, exact-action approval/denial, a drag header, Pin, X11 Sticky, bottom-left placement, X-to-hide activation, and a selected-brain memory inspector. The CLI supports `ask --file <path>`, `ask --output <path.txt|path.md>`, and both options together. Source verification and installed acceptance remain separate; check the active executable before making installed-behavior claims. The current engine selects bounded recent exchanges per turn; persistent brains restore their own completed records after restart, while a disabled General store uses transient SQLite. MVP 4 P1 adds disabled-by-default local speech configuration and bounded fixture probes for Moonshine and Pocket TTS. P2 adds push-to-talk capture and P3 sends the final transcript through the existing Ask path, then speaks a completed answer. P4 adds opt-in bounded LLM streaming for source-built voice turns, with answer-only phrases played sequentially while generation continues. P5 adds exact-turn cancellation, daemon settlement status and prompt local playback stop. P6 source adds an optional X11 hold/release hotkey and task-owned audio cleanup. The owner accepted the P2/P3 gates, including a P3 physical microphone turn and spoken follow-up; P4/P5 passed isolated native and live-model gates. Their receipts preserve failed attempts and limits. Unified context, topic routing, indexed retrieval and permissioned screen grounding are integrated in source; live desktop and model qualification remain open.

Automated source checks pass. An isolated daemon using the configured LM Studio model completed a selected README read, system inspection, denied write, and approved temporary-file write; exact outcomes are in [TOOLS.md](docs/TOOLS.md). The current desktop approval flow and installed build still need graphical acceptance.

## Desktop GUI decision

[Slint](https://slint.dev/) is the locked UI toolkit. The GUI remains a client of the existing IPC/daemon. X11 positioning and Sticky use small `x11rb` adapters. Sticky is available only when the Slint backend exposes an X11 window handle. Pin and Sticky default off and work independently. Slint remains the toolkit; animated transparent overlay behavior and resource use must be qualified separately from this working popup. See the [roadmap](docs/ROADMAP.md), [course](docs/COURSE.md), and [architecture](docs/ARCHITECTURE.md).

## MVP 2 — Rust-native tool agent

The source implements four model-facing tools: `read` for one user-selected UTF-8 file (first 4096 bytes, explicitly marked if truncated), `inspect` for Linux system facts, `open` for validated websites and installed desktop application IDs, and `write` for up to 2048 bytes at a user-selected `.txt` or `.md` destination. Open and write require an exact-action, expiring one-use confirmation from the CLI or Slint client. The loop validates structured calls and Gemma 4 native call markup, executes sequentially, returns matched results, and keeps tool traffic transient. The transcript messages can be selected and copied. No unrestricted shell execution. [TOOLS.md](docs/TOOLS.md) defines the contract; [COURSE.md](docs/COURSE.md) starts the next hands-on phase at MVP 4.1.

## Locked agent home

Dope Agent uses one per-user home at `~/.config/dope-agent/`: an optional human-editable `config.env`, general SQLite `memory.db`, private project brains and optional `logs/`. New profiles save general memory by default; an existing explicit `DOPE_MEMORY_ENABLED=false` keeps General transient and does not create `memory.db`. Each registered project has its own private persistent brain. The existing IPC socket/lock remain in `$XDG_RUNTIME_DIR`, independent of the current working directory. See [Filesystem/configuration contract](docs/CONFIG.md).

Saved memory can be inspected as short previews with `dope-agent memory list [before-id]` or the popup's **Memory** button. Select an ID in the popup and confirm deletion, or run `dope-agent memory delete <id>` in an interactive terminal and type `yes`. Both clients also complete the daemon's one-use approval exchange. Deletion removes one complete exchange from the database and, when persistence is enabled, rebuilds current working context before another Ask. When General persistence is disabled, listing/deletion can still open its previously saved database without creating one; current General context remains transient. Created project brains persist independently. A missing or invalid database reports an error. These commands are user controls, not model-facing tools. See [Memory and context](docs/MEMORY.md) for privacy and deletion limits.

## Run the current program

Requires Linux, a recent stable Rust toolchain supporting edition 2024 and the standard library file-lock APIs, and a user session with `XDG_RUNTIME_DIR` set. For model requests, run an OpenAI-compatible local model server at `http://127.0.0.1:1234`. Set its loaded model identifier in `~/.config/dope-agent/config.env` with `DOPE_AGENT_MODEL=...`; the built-in default is `qwen3-0.6b`. The daemon reads this optional file at startup. It does not currently use a process-environment override for the model.

In one terminal, if the user service is not already running:

```sh
cargo run -- run
```

In another:

```sh
cargo run -- ping
cargo run -- uptime
cargo run -- ask "Hello"
cargo run -- ask --file README.md "Summarize the beginning of this file"
cargo run -- ask --output /tmp/my-note.txt "Save a short note"
cargo run -- ask --file README.md --output /tmp/summary.md "Summarize and save it"
cargo run -- memory list
cargo run -- memory delete 1
```

The CLI also supports `help` and `version`. Stop a foreground daemon with Ctrl-C. Service management remains available through the existing Makefile targets when a user service is installed.

For source builds, use the [example config](config.env.example) for explicit Voice Lab or managed speech settings. The offline installer below creates a bundled Balanced profile only when `config.env` does not already exist. `voice status` reports daemon-observed managed worker state; `voice probe /path/to/mono-16k-pcm16.wav` sends one bounded final transcription and one Pocket synthesis request without opening the microphone or playing sound. The Slint voice control captures only while held; optional `DOPE_VOICE_HOTKEY` gives the same press/release behavior on X11. See [CONFIG.md](docs/CONFIG.md) for exact settings and limits.

**Offline Mint x86_64 package:** on the build machine, run `cargo build --release --locked` and `python3 packaging/build.py --stage /path/to/pinned-C1-stage --output /path/to/dope-agent-offline.tar.gz`. The builder verifies every C1 asset hash and emits one archive with the executable, native speech assets, notices, launcher and user unit. On a target machine, run `tar -xzf dope-agent-offline.tar.gz -C /path/to/empty-directory`, then `/path/to/empty-directory/install.sh`. The target needs no Rust, Python environment, Voice Lab checkout, network, HF login or speech download. The installer verifies all payload hashes, installs to `~/.local/share/dope-agent/versions/`, switches `current` atomically, and keeps `previous` for `install.sh rollback`. It does not start or restart a service. To start after installation, run `systemctl --user daemon-reload && systemctl --user enable --now dope-agent`; launch the menu entry or `dope-agent desktop`. Existing profile files and Cinnamon shortcuts are left in place. A pre-existing regular `~/.local/bin/dope-agent` must be moved aside by its owner before installation. A local reasoning model remains separately required for answers. See the [C6 receipt](docs/tasks/c-managed-tts/qualification/C6-installer-and-settings.md) and unresolved [P7 native voice gate](docs/tasks/mvp4/qualification/P7-full-voice-experience.md).

The Slint **Settings** button shows observed managed speech state, the selected Moonshine/Pocket models and voice, and separate reasoning-server reachability. It offers an explicit switch to external local Voice Lab, retaining its endpoint fields. It also lists microphone and speaker devices, model, token-budget and memory settings. Saving validates and privately writes `config.env`. In the installed app with the account's normal profile, Save restarts the user daemon and refreshes its speech state and the desktop hotkey; a failed restart remains visible. An isolated or source-built client saves without touching the installed service. Save does not start Voice Lab or a reasoning server.

`make dev-install` retains the binary-only development install; `make install` deliberately points to the offline archive. `make deploy` remains development-only and restarts the user service. Installing a new executable does not replace an already-running desktop process: restart that client to use the new desktop build. Use `make status` and `make logs` to inspect a service.

```sh
make verify
```

This formats source, checks and lints all targets, and runs tests. Use `cargo fmt --all -- --check` for a non-mutating format check. For the MVP work, use compilation and focused tests where valuable, then a separate desktop/local-model acceptance run.

## Documentation and learning

- [Product principles](docs/PRINCIPLES.md): Voice, Memory, Speed, Accuracy and supporting invariants.
- [Product roadmap](docs/ROADMAP.md): MVP milestones and acceptance gates.
- [Project selection and isolated brains](docs/PROJECTS.md): automatic Mentor Mode from selected project, Slint project page and per-project SQLite stores.
- [Mentor contract and tasks](docs/MENTOR.md): learner-led project guidance, permissions and terminal-scoping contract.
- [Voice experience](docs/VOICE.md): local runtime choices, interaction, streaming and cancellation contracts.
- [Companion specification](docs/COMPANIONS.md): planned overlay, presence modes, animation state, safe packs, prompt kits and jfin.dev community.
- [MVP 4 implementation prompts](docs/tasks/mvp4/README.md): ordered, separately authorized Codex tasks.
- [System architecture](docs/ARCHITECTURE.md): current code and proposed component boundaries.
- [Filesystem and configuration contract](docs/CONFIG.md): locked single agent-home layout, env-file design and implementation milestones.
- [Memory and context](docs/MEMORY.md): current v1 persistence and selected unified document storage design.
- [Context engine](docs/CONTEXT.md): sole memory authority, retrieval, screen grounding and scheduling.
- [MVP 5 implementation prompts](docs/tasks/mvp5/README.md): staged, separately authorized migration and context work.
- [Tool contracts and agent loop](docs/TOOLS.md): four-tool protocol, authorization and limits.
- [Rust course](docs/COURSE.md): feature-first exercises, historical checkpoint and post-MVP backlog.
- [Instructor contract](AGENTS.md): how AI assistance supports the learner without doing the exercises for them.

The learner writes the implementation. Planned features are not promises of current functionality.

Desktop requests start immediately with a subtle processing status. After two seconds, a still-pending visible request may show “Got it. I’m working on that.” Voice requests may also speak it; an eligible answer phrase or final result suppresses or interrupts the cue. See [the voice contract](docs/VOICE.md) for timing and qualification limits.

The isolated [parallel Mentor provisional response](docs/tasks/mentor-mode/qualification/11-parallel-provisional-2026-12-29.md) is disabled by default. Mock tests passed, while live-model latency, memory, audio and installed gates remain OPEN.

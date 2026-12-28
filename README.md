# Dope Agent

A local-first, general-purpose Linux computer assistant written in Rust, and a hands-on course in building it yourself.

The first target is a Linux Mint/Cinnamon/X11 desktop assistant built with **Slint + Rust**. It has a frameless popup, text requests and replies, a drag header, bottom-left placement, independent Pin and Sticky controls, and a single-instance activation socket for a Cinnamon shortcut. A bounded Rust-native tool loop supports read, inspect, open and write. Managed local speech and an offline package are present, with full physical voice qualification still open. MVP 5 Stacks 1–3 provide one SQLite context authority, private turns, indexed recall, owner correction/forget, request-scoped topic return and source-qualified on-demand screen grounding. **Voice, Memory, Speed and Accuracy** are the core product. This is a general-purpose personal assistant, not a coding agent. There is no mandatory chat selection.

## Selected architecture — unified context (Stack 1 implemented)

Dope Agent uses one SQLite-backed document-relational engine for completed text and finalized voice exchanges and explicit user corrections. With persistence disabled, the same engine uses in-memory SQLite; private turns are isolated. Indexed eligible recall and a bounded read-only activity projection are built for each request. Settings offers Memory enabled (on by default) and Screen monitor (off by default); Screen monitor is the only main-window checkbox and updates the same setting. When enabled, the daemon samples the entire local X11 display on a configurable timer and normal questions use saved activity through the same context engine, without taking a new screenshot. Raw images remain transient. When the exact loaded local model advertises at least two parallel request slots, changed screens can also produce bounded uncertain activity records and the compaction timer groups them into durable episodes. Up to three recent, eligible saved display records can enter each normal question as uncertain background evidence; the latest question remains the directive. Text-only memory consolidation runs on the same timer. An arriving question invalidates background proposals before commit; background inference uses a separate admission lane so a timed-out maintenance call does not block Ask. Full MVP 5 live qualification remains partial. See [context contract](docs/CONTEXT.md), [memory contract](docs/MEMORY.md) and [MVP 5 implementation prompts](docs/tasks/mvp5/README.md). The old five-exchange transcript was retired from source; an existing v1 database is left untouched until a separate operator action retires it.

## Projects and automatic Mentor Mode (in progress)

A **Projects** button in the top header will open an in-window project selection page where you can register an existing working directory or create a new project. Selecting a project automatically activates a learner-first **Mentor Mode** and replaces the header's "Dope Agent" title with the selected project name. Returning to General Assistant restores normal behavior. Each project gets a **separate physical SQLite `memory.db`** under `~/.config/dope-agent/projects/<stable-id>/`, isolated from all other projects and the existing general `~/.config/dope-agent/memory.db`. All brains use the same unified context-engine implementation; there will be no automatic cross-project recall.

A selected project's root is the authorized scope for bounded file reads. Diagnostic terminal commands require **separate explicit permission and a Linux OS sandbox**; a process working directory alone does not restrict file access. Source edits remain learner-led, and project selection does not grant screen capture or always-on audio. Registry and in-window management are implemented on the Mentor integration branch; selection and teaching remain pending: see [project architecture](docs/PROJECTS.md), [Mentor teaching contract](docs/MENTOR.md) and [implementation prompt stack](docs/tasks/mentor-mode/README.md).

## Long-term experience: animated desktop companions (planned)

The intended main desktop interface is an expressive **customizable animated creature**, visible persistently or only on a configurable hotkey, with a background-only mode too. Real listening, thinking, speaking and failure events drive its animation. The current popup will remain accessible as a full **Slint settings/management window** for text, models, memory, action approvals, diagnostics and tasks needing a GUI. Closing either UI never shuts down the Rust daemon or clears context.

Future **Companion Packs** will let users replace appearance and animations, choose built-in creatures, and generate their own sprites using supplied prompt kits. Users may eventually share validated packs on **jfin.dev**. None of the overlay, pack loader, prompt kits or community gallery is implemented today. See [Companion specification](docs/COMPANIONS.md) and [roadmap](docs/ROADMAP.md).

## Current state

The source has a CLI, long-running daemon, JSON-over-Unix-socket IPC, bounded worker threads, structured logging, blocking typed chat and opt-in streamed voice inference, and a Slint desktop client. The desktop has Ask/reply/error states, path fields for per-turn file selection, exact-action approval/denial, a drag header, Pin, X11 Sticky, bottom-left placement, close-to-hide activation, an active-context inspector and a “Private next” control. The CLI supports `ask --private`, `ask --file <path>`, `ask --output <path.txt|path.md>`, and their permitted combinations. Source verification and installed acceptance remain separate; check the active executable before making installed-behavior claims. Normal exchanges live in one engine, and enabled new-store records are available after restart. MVP 4 P1 adds disabled-by-default local speech configuration and bounded fixture probes for Moonshine and Pocket TTS. P2 adds push-to-talk capture and P3 sends the final transcript through the existing Ask path, then speaks a completed answer. P4 adds opt-in bounded LLM streaming for source-built voice turns, with answer-only phrases played sequentially while generation continues. P5 adds exact-turn cancellation, daemon settlement status and prompt local playback stop. P6 source adds an optional X11 hold/release hotkey and task-owned audio cleanup. The owner accepted the P2/P3 gates, including a P3 physical microphone turn and spoken follow-up; P4/P5 passed isolated native and live-model gates. Their receipts preserve failed attempts and limits. The current source presents Memory enabled and Screen monitor as two Settings checkboxes; the latter periodically samples bounded full-display X11 frames and takes a fresh frame for screen-related questions. The earlier selected-window grants remain in historical receipts and CLI compatibility. Real vision-provider and installed acceptance remain open.

Automated source checks pass. An isolated daemon using the configured LM Studio model completed a selected README read, system inspection, denied write, and approved temporary-file write; exact outcomes are in [TOOLS.md](docs/TOOLS.md). The current desktop approval flow and installed build still need graphical acceptance.

## Desktop GUI decision

[Slint](https://slint.dev/) is the locked UI toolkit. The GUI remains a client of the existing IPC/daemon. X11 positioning and Sticky use small `x11rb` adapters. Sticky is available only when the Slint backend exposes an X11 window handle. Pin and Sticky default off and work independently. Slint remains the toolkit; animated transparent overlay behavior and resource use must be qualified separately from this working popup. See the [roadmap](docs/ROADMAP.md), [course](docs/COURSE.md), and [architecture](docs/ARCHITECTURE.md).

The current source window has Mini (460 × 420) and Extended (460 × up to three quarters of the selected monitor height) modes, a model selector, mute, and a file or image picker. The context inspector opens in Extended mode. These restored controls passed source checks and an isolated X11 size toggle; live model, attachment, voice, and installed-window acceptance remain open.

## MVP 2 — Rust-native tool agent

The source implements four model-facing tools: `read` for one user-selected UTF-8 file (first 4096 bytes, explicitly marked if truncated), `inspect` for Linux system facts, `open` for validated websites and installed desktop application IDs, and `write` for up to 2048 bytes at a user-selected `.txt` or `.md` destination. Open and write require an exact-action, expiring one-use confirmation from the CLI or Slint client. The loop validates structured calls and Gemma 4 native call markup, executes sequentially, returns matched results, and keeps tool traffic transient. The transcript messages can be selected and copied. No unrestricted shell execution. [TOOLS.md](docs/TOOLS.md) defines the contract; [COURSE.md](docs/COURSE.md) starts the next hands-on phase at MVP 4.1.

## Locked agent home

Dope Agent uses one per-user home at `~/.config/dope-agent/`: an optional human-editable `config.env`, private SQLite `memory.db` enabled for new profiles, and optional `logs/`. The new version-8 store is enabled for new profiles; set `DOPE_MEMORY_ENABLED=false` and restart the daemon to keep only transient context. It retains up to 500 completed exchanges and selects up to 16 for a bounded prompt snapshot. An existing v1 file is rejected unchanged until a separate operator retirement. Memory defaults on for new profiles. An existing explicit off choice is preserved; a new profile creates the private database at daemon startup. The existing IPC socket/lock remain in `$XDG_RUNTIME_DIR`, independent of the current working directory. See [Filesystem/configuration contract](docs/CONFIG.md).

Active context can be inspected as short previews with `dope-agent memory list [before-id]` or the popup's **Memory** button. Select an ID in the popup and confirm forgetting, or run `dope-agent memory delete <id>` in an interactive terminal and type `yes`. Both clients complete the daemon's one-use approval exchange. Forget removes one new-store exchange transactionally; the next Ask reads surviving documents. When persistence is disabled, these controls address the active transient engine and do not open an older disk file. These commands are user controls, not model-facing tools. See [Memory and context](docs/MEMORY.md) for privacy and deletion limits.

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

The Slint **Settings** button shows observed managed speech state, the selected Moonshine/Pocket models and voice, and separate reasoning-server reachability. It offers an explicit switch to external local Voice Lab, retaining its endpoint fields. It also lists microphone and speaker devices, model, token-budget and memory settings. Saving validates and privately writes `config.env`. In the installed app with the account's normal profile, Save restarts the user daemon and refreshes its speech state and the desktop hotkey; a failed restart remains visible. An isolated or source-built client saves without touching the installed service. Save does not start Voice Lab or a reasoning server. The X11 voice hotkey summons or raises an unfocused window on key-down. A quick tap hides an already focused window and keeps its position for the next summon; holding for 300 ms starts push-to-talk without hiding it.

`make dev-install` retains the binary-only development install; `make install` deliberately points to the offline archive. `make deploy` remains development-only and restarts the user service. Installing a new executable does not replace an already-running desktop process: close that process and summon the assistant again to use the new desktop build. Use `make status` and `make logs` to inspect a service.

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
- [Memory and context](docs/MEMORY.md): current version-8 context engine, historical v1 behavior and derived-record lifecycle.
- [Context engine](docs/CONTEXT.md): sole memory authority, retrieval, screen grounding and scheduling.
- [MVP 5 implementation prompts](docs/tasks/mvp5/README.md): Stacks 1–4 source-qualified; [Stack 5 P10](docs/tasks/mvp5/qualification/stack-05-p10.md) records its historical partial qualification. Full-display background observation and timed consolidation have source fixtures and a parallel-capacity gate. The current source collects bounded application, focus, action and visual-cue detail with up to three recent observations as continuity hints; live detail quality, physical voice and installed responsiveness still need direct acceptance.
- [Tool contracts and agent loop](docs/TOOLS.md): four-tool protocol, authorization and limits.
- [Rust course](docs/COURSE.md): feature-first exercises, historical checkpoint and post-MVP backlog.
- [Instructor contract](AGENTS.md): how AI assistance supports the learner without doing the exercises for them.

The learner writes the implementation. Planned features are not promises of current functionality.

Desktop requests start immediately with a subtle processing status. After two seconds, a still-pending visible request may show “Got it. I’m working on that.” Voice requests may also speak it; an eligible answer phrase or final result suppresses or interrupts the cue. See [the voice contract](docs/VOICE.md) for timing and qualification limits.

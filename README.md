# Dope Agent

A local-first, general-purpose Linux computer assistant written in Rust, and a hands-on course in building it yourself.

The next target is a usable Linux Mint/X11 desktop assistant built using **Slint + Rust**: summon a custom frameless popup with a configurable shortcut, type a request, see the model response in the same window, then dismiss/reopen without resetting the daemon's working context. The window will be draggable, corner-positioned, and offer independent always-on-top Pin and all-workspaces Sticky controls. Safe native actions, basic restart-safe memory, and later refinements follow. Voice and advanced context management are deferred. There is no mandatory chat selection.

## Current state

The source has a CLI, long-running daemon, JSON-over-Unix-socket IPC, bounded worker threads, structured logging, and blocking local chat-completion requests. The five most recent successful exchanges are kept in process memory, and prompt assembly enforces a conservative configured budget while preserving the latest request. Restarting the daemon loses that history. A `config.env` reader and agent-home path derivation exist. Persistent recall, topic routing, hotkey, Slint popup, voice and desktop actions are not implemented. Slint is **selected in planning**, but GUI code and dependencies have not been added. The mock HTTP provider test still needs verification; a live model and desktop acceptance run are separate from source inspection.

## Desktop GUI decision

[Slint](https://slint.dev/) is the locked UI toolkit for the desktop client; the earlier Zenity prototype is dropped. First learner exercise: create `src/desktop/mod.rs`, `ui/assistant.slint`, `build.rs`, and add compatible Slint dependencies. The GUI remains a client of the existing IPC/daemon. Pin (always-on-top) and Sticky (all X11 workspaces) are independent; Sticky requires a small Cinnamon/X11 adapter and live verification. See the [roadmap](docs/ROADMAP.md), [course](docs/COURSE.md), and [architecture](docs/ARCHITECTURE.md).

## Locked agent home

Dope Agent uses one per-user home at `~/.config/dope-agent/`: an optional human-editable `config.env`, future SQLite `memory.db`, and optional `logs/`. `AgentPaths` and config-file reading are implemented, but the program does not create these files or the database. The existing IPC socket/lock remain in `$XDG_RUNTIME_DIR`, independent of the current working directory. See [Filesystem/configuration contract](docs/CONFIG.md).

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
```

The CLI also supports `help` and `version`. Stop a foreground daemon with Ctrl-C. Service management remains available through the existing Makefile targets when a user service is installed.

If you have already installed your own `dope-agent.service`, `make status` inspects it and `make logs` follows its journal. `make deploy` builds and restarts that user service, so use it only when you intend to replace a running instance. The service unit is not shipped in this repository.

```sh
make verify
```

This formats source, checks and lints all targets, and runs tests. Use `cargo fmt --all -- --check` for a non-mutating format check. For the MVP work, use compilation and focused tests where valuable, then a separate desktop/local-model acceptance run.

## Documentation and learning

- [Product roadmap](docs/ROADMAP.md): four MVP milestones, first desktop slice and acceptance gates.
- [System architecture](docs/ARCHITECTURE.md): current code and proposed component boundaries.
- [Filesystem and configuration contract](docs/CONFIG.md): locked single agent-home layout, env-file design and implementation milestones.
- [Memory and context](docs/MEMORY.md): basic transcript persistence versus later memory features.
- [Rust course](docs/COURSE.md): feature-first exercises, historical checkpoint and post-MVP backlog.
- [Instructor contract](AGENTS.md): how AI assistance supports the learner without doing the exercises for them.

The learner writes the implementation. Planned features are not promises of current functionality.

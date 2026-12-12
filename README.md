# Dope Agent

A local-first, general-purpose Linux computer assistant written in Rust, and a hands-on course in building it yourself.

The first target is a Linux Mint/Cinnamon/X11 desktop assistant built with **Slint + Rust**. It has a frameless popup, text requests and replies, a drag header, bottom-left placement, independent Pin and Sticky controls, and a single-instance activation socket for a Cinnamon shortcut. An initial Rust-native file-read loop is present; restart-safe memory follows in a later MVP. Voice and advanced context management are deferred. There is no mandatory chat selection.

## Current state

The source has a CLI, long-running daemon, JSON-over-Unix-socket IPC, bounded worker threads, structured logging, blocking local chat-completion requests, and a Slint desktop client. The desktop has Ask/reply/error states, a drag header, Pin, X11 Sticky, one-time bottom-left placement, and close-to-hide with single-instance activation. The CLI also supports `ask --file <path> <message>` with one authorized, bounded read and a required tool result before a final answer. The user's installed executable, Cinnamon shortcut, and crash recovery were confirmed before this pass; this source build has not replaced that installation. The five most recent successful exchanges remain in daemon memory, and restarting the daemon loses them. Persistent recall, topic routing, voice, other model tools and native actions are not implemented. Source tests pass; live model acceptance and a complete installed-desktop run remain separate checks.

## Desktop GUI decision

[Slint](https://slint.dev/) is the locked UI toolkit. The GUI remains a client of the existing IPC/daemon. X11 positioning and Sticky use small `x11rb` adapters. Sticky is available only when the Slint backend exposes an X11 window handle. Pin and Sticky default off and work independently. See the [roadmap](docs/ROADMAP.md), [course](docs/COURSE.md), and [architecture](docs/ARCHITECTURE.md).

## Partial MVP 2 — Rust-native tool agent

Dope Agent adopts Pi's *small, composable tool* idea, not Pi's TypeScript runtime. `read` is implemented for an explicitly selected file; `inspect`, `open` and `write` remain planned. The model sends structured OpenAI-compatible tool calls; Rust validates permissions, executes the allowed read and returns a bounded result. A file request fails if no successful read occurs. No unrestricted shell execution. [TOOLS.md](docs/TOOLS.md) defines the contract; [COURSE.md](docs/COURSE.md) tracks the learner exercises.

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
cargo run -- ask --file README.md "Summarize this file"
```

The CLI also supports `help` and `version`. Stop a foreground daemon with Ctrl-C. Service management remains available through the existing Makefile targets when a user service is installed.

`make install` builds and copies the executable to `~/.local/bin/dope-agent`; `make deploy` also restarts the user daemon service. Neither target changes Cinnamon shortcuts or service configuration. The service unit is not shipped here. Installing a new executable does not replace an already-running desktop process: close that process and summon the assistant again to use the new desktop build. Use `make status` and `make logs` to inspect an existing service.

```sh
make verify
```

This formats source, checks and lints all targets, and runs tests. Use `cargo fmt --all -- --check` for a non-mutating format check. For the MVP work, use compilation and focused tests where valuable, then a separate desktop/local-model acceptance run.

## Documentation and learning

- [Product roadmap](docs/ROADMAP.md): four MVP milestones, first desktop slice and acceptance gates.
- [System architecture](docs/ARCHITECTURE.md): current code and proposed component boundaries.
- [Filesystem and configuration contract](docs/CONFIG.md): locked single agent-home layout, env-file design and implementation milestones.
- [Memory and context](docs/MEMORY.md): basic transcript persistence versus later memory features.
- [Tool contracts and agent loop](docs/TOOLS.md): current read workflow, planned tool protocol, authorization and limits.
- [Rust course](docs/COURSE.md): feature-first exercises, historical checkpoint and post-MVP backlog.
- [Instructor contract](AGENTS.md): how AI assistance supports the learner without doing the exercises for them.

The learner writes the implementation. Planned features are not promises of current functionality.

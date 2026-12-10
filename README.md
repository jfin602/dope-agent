# Dope Agent

A local-first, general-purpose Linux computer assistant written in Rust, and a hands-on course in building it yourself.

The target experience is one continuously available assistant: summon it with a global hotkey, type or speak, dismiss it, and resume naturally later. The assistant manages its own context and memory; no chat selection or manual session management is required. Voice, a lightweight overlay, authorized desktop awareness and safe native actions are planned.

## Current state

At the source baseline [3.3](https://github.com/jfin602/dope-agent/commit/5c2b807c35c6a93488ff15383c5d20c04d3ae4d2), the project has a CLI, a long-running daemon, JSON-over-Unix-socket IPC, bounded worker threads, structured logging, Linux RAM reporting, and blocking local chat-completion requests. Successful exchanges are kept in process memory. Restarting the daemon loses them; the history is currently unbounded. Persistent recall, automatic context routing, hotkeys, overlay, voice and model-driven actions are not implemented.

## Run the current program

Requires Linux, a recent stable Rust toolchain supporting edition 2024 and the standard library file-lock APIs, and a user session with XDG_RUNTIME_DIR set. For model requests, run an OpenAI-compatible local model server at http://127.0.0.1:1234 and set DOPE_AGENT_MODEL to its loaded model identifier (default: qwen3-0.6b).

In one terminal, if the user service is not already running:

```sh
cargo run -- run
```

In another:

```sh
cargo run -- ping
cargo run -- uptime
cargo run -- stats
cargo run -- memory
cargo run -- ask "Hello"
```

The memory command currently reports system RAM, not assistant memories. The CLI supports help, version, hello, echo and service start/stop/status as well. Stop a foreground daemon with Ctrl-C.

If you have already installed your own dope-agent.service, use make deploy to rebuild and restart it, make status to inspect it, and make logs for its journal. The service unit is not shipped in the current repository; do not assume it exists on a fresh install.

```sh
make verify
```

This formats source, checks and lints all targets, and runs tests. Use cargo fmt --all -- --check for a non-mutating format check.

## Documentation and learning

- [Product roadmap](docs/ROADMAP.md): target behavior, scope and milestone gates.
- [System architecture](docs/ARCHITECTURE.md): current code and proposed component boundaries.
- [Memory and context](docs/MEMORY.md): persistent memory, automatic topic switching, budgets and retention.
- [Rust course](docs/COURSE.md): incremental exercises, current checkpoint and acceptance checks.
- [Instructor contract](AGENTS.md): how AI assistance supports the learner without doing the exercises for them.

The learner writes the implementation. Planned features are not promises of current functionality.

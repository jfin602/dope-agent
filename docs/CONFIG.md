# Agent home and configuration — locked decision

Status: **Approved architectural decision (2026-12-10)**. `AgentPaths` and optional `config.env` parsing are implemented in `src/config.rs`. The daemon opens the private, versioned SQLite store at startup only when memory is explicitly enabled; user-initiated inspection/deletion may open an existing store while writes are disabled. Optional file logs are not implemented. A missing config file uses built-in defaults, including memory disabled.

## One persistent agent home

Dope Agent uses **one default persistent home directory** on the supported Linux Mint desktop:

```text
~/.config/dope-agent/
├── config.env       # Optional human-editable model and context-budget settings
├── memory.db        # Created only when DOPE_MEMORY_ENABLED=true
└── logs/            # Reserved for optional privacy-safe file logs
```

This deliberate product choice keeps settings, database and optional logs together rather than splitting them between `~/.config` and `~/.local/share`. It is a **per-user application home**, independent of the process's current working directory, shell launch location, project directory, or whichever task the assistant is performing. Do not infer this path from `std::env::current_dir()`. A future explicit override/profile feature may change the root, but no override mechanism is established yet.

`config.env` and `memory.db` are **separate files** with different lifecycles, housed under the same parent. Do not move configuration into SQLite just to eliminate a file, or write transcript records into the env file.

## Runtime files remain separate

The live IPC socket and its instance lock are **transient** and remain under `$XDG_RUNTIME_DIR`, not in the persistent home. Today's implementation uses `$XDG_RUNTIME_DIR/dope-agent.sock` and the related lock path. Do not change or silently migrate that location while implementing this directory decision.

The app may report to the systemd user journal as it does today; the `logs/` directory is a reserved future option, **not** a requirement to duplicate logs or create plaintext transcripts. Default logging must not include raw conversations, secrets, screenshots, clipboard content or private turns.

## Configuration contract

The current loader reads a plain `KEY=VALUE` file named `config.env` **as data**, without shell execution or interpolation. Supported keys (illustrative values, not a claim about any loaded model):

```dotenv
DOPE_AGENT_MODEL=qwen3-0.6b
DOPE_AGENT_ENDPOINT=http://127.0.0.1:1234/v1/chat/completions
DOPE_CONTEXT_TOKENS=8192
DOPE_OUTPUT_TOKENS=512
DOPE_HEADROOM_TOKENS=512
DOPE_MEMORY_ENABLED=false
```

Current resolution: built-in defaults are overridden by values in `config.env`; the loader does **not** apply process-environment overrides for these settings. `DOPE_MEMORY_ENABLED` accepts only `true` or `false` and defaults to `false`. To enable durable transcripts, put `DOPE_MEMORY_ENABLED=true` in `~/.config/dope-agent/config.env` and start a source-built daemon with that setting. The loader validates keys, numeric values and the local HTTP endpoint at daemon startup. The built-in `8192` context setting is an estimate, not a detected or guaranteed model-server limit. Future environment override precedence remains an open decision.

`AgentPaths` in `src/config.rs` derives the persistent home and child paths from `HOME`; the runtime socket is resolved separately. Keep the simple parser unless a concrete feature needs more.

## Persistence and security

- The program does not create `config.env` or `logs/`. When memory is disabled, it does not create the application directory or `memory.db`; when enabled, it creates/opens the private store at startup. An existing `~/.config` parent is required.
- Restrict the persistent home and logs directory to the current user (target mode `0700`) and private files to the current user (target mode `0600`); validate ownership and unsafe filesystem substitutions at appropriate boundaries.
- The schema is version 1: one row per complete exchange with a stable integer ID, UTC creation time, original user prompt, final answer and `tool_backed` marker. The database holds up to 500 completed pairs and rejects prompts over 4096 bytes or final answers over 32 KiB. Enabled startup restores the newest five before IPC starts; prompt budgeting can omit older pairs without deleting persisted history. Unknown schemas and corrupt databases are rejected without reset or migration.
- `memory list [before-id]` and the popup inspector show ten records per page, newest first, with at most 48 bytes of each prompt/answer preview. `memory delete <id>` and popup deletion require user confirmation and the daemon's one-use approval. Deletion removes one complete row transactionally and rebuilds enabled working history from surviving saved pairs before another Ask. A missing ID is an error. With writes disabled, existing saved data can still be listed/deleted; a missing database reports an error and is never created by those commands. Disabled working history is not hydrated from storage.
- Deletion is a logical SQLite deletion, not guaranteed secure wiping of journal files, backups or filesystem remnants. No automatic backup or migration exists; preserve a separate backup before any future schema move. SQLite is not encryption.
- Never commit live `config.env`, `memory.db`, or log data. Provide an example config without secrets when implementing this feature, plus suitable ignore rules and a migration/backup story before supporting moves.
- MVP 3 includes basic inspect/delete and bounded restore. Add correction, private-mode policy and richer retention before offering stronger memory guarantees.

## Course integration and verification

- **MVP 1:** use existing configuration and IPC while building the visible desktop slice. A model-server context limit still needs a real-model check.
- **MVP 3:** `MemoryStore::open_at` opens an existing private parent; when enabled, `open_for_paths` creates only the application directory at daemon startup. The store checks ownership, modes, path types, corruption and schema version without data loss. Completed successful exchanges are inserted and old complete rows pruned in one transaction. Startup restores the newest five; typed owner-only IPC supports bounded inspection and one-ID deletion with immediate working-context rebuild.
- **Later:** decide whether environment overrides are needed; verify service startup from any working directory and harden file ownership/permissions.

Automated tests and isolated qualification use temporary agent homes; the installed service was not replaced. See [ARCHITECTURE.md](ARCHITECTURE.md), [MEMORY.md](MEMORY.md), [ROADMAP.md](ROADMAP.md), [COURSE.md](COURSE.md), [../AGENTS.md](../AGENTS.md), and [../README.md](../README.md).

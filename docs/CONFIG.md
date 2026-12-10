# Agent home and configuration — locked decision

Status: **Approved architectural decision (2026-12-10)**. The directories and config-file loader described below are **not implemented** yet; existing environment-variable and IPC behavior remains as documented in README.md.

## One persistent agent home

Dope Agent uses **one default persistent home directory** on the supported Linux Mint desktop:

```text
~/.config/dope-agent/
├── config.env       # Human-editable agent, model and context-budget settings
├── memory.db        # Future SQLite unified transcript and derived memories
└── logs/            # Reserved for optional privacy-safe file logs
```

This deliberate product choice keeps settings, database and optional logs together rather than splitting them between `~/.config` and `~/.local/share`. It is a **per-user application home**, independent of the process's current working directory, shell launch location, project directory, or whichever task the assistant is performing. Do not infer this path from `std::env::current_dir()`. A future explicit override/profile feature may change the root, but no override mechanism is established yet.

`config.env` and `memory.db` are **separate files** with different lifecycles, housed under the same parent. Do not move configuration into SQLite just to eliminate a file, or write transcript records into the env file.

## Runtime files remain separate

The live IPC socket and its instance lock are **transient** and remain under `$XDG_RUNTIME_DIR`, not in the persistent home. Today's implementation uses `$XDG_RUNTIME_DIR/dope-agent.sock` and the related lock path. Do not change or silently migrate that location while implementing this directory decision.

The app may report to the systemd user journal as it does today; the `logs/` directory is a reserved future option, **not** a requirement to duplicate logs or create plaintext transcripts. Default logging must not include raw conversations, secrets, screenshots, clipboard content or private turns.

## Configuration contract

Use a plain `KEY=VALUE` file named `config.env`, parsed **as data**, not executed or sourced as shell code. No arbitrary shell commands or implicit interpolation. Initial proposed keys (illustrative values, not a claim about any loaded model):

```dotenv
DOPE_AGENT_MODEL=qwen3-0.6b
DOPE_AGENT_ENDPOINT=http://127.0.0.1:1234/v1/chat/completions
DOPE_CONTEXT_TOKENS=8192
DOPE_OUTPUT_TOKENS=512
DOPE_HEADROOM_TOKENS=512
```

Proposed resolution precedence when the loader is implemented: typed built-in defaults < `config.env` < explicitly supplied process environment variables. Parse and validate at daemon startup, surface malformed values instead of silently assuming defaults, and keep server/model context capacity consistent with the provider configuration. Numeric defaults remain provisional until the corresponding lesson tests them; in particular, `8192` is an **example**, not a detected or guaranteed LM Studio context limit.

Use a single `AgentPaths` representation in the eventual configuration module to derive the persistent home and its child paths; the runtime socket is resolved separately. Initially use standard-library paths and a simple parser; avoid introducing a configuration framework before a lesson justifies it.

## Persistence and security

- Create directories/files only when their feature is implemented; documentation alone must not imply that `memory.db`, `config.env` or `logs/` already exists.
- Restrict the persistent home and logs directory to the current user (target mode `0700`) and private files to the current user (target mode `0600`); validate ownership and unsafe filesystem substitutions at appropriate boundaries.
- The database will hold permitted durable transcripts and memory records; bounded *working context* is distinct and may discard old in-memory exchanges without deleting persisted history.
- Never commit live `config.env`, `memory.db`, or log data. Provide an example config without secrets when implementing this feature, plus suitable ignore rules and a migration/backup story before supporting moves.
- Support explicit inspect/correct/forget, private-mode policy and retention before treating durable memory as an always-on guarantee. SQLite itself is not encryption.

## Course integration and verification

- **Phase 3 / 3.6:** budget estimates and prompt selection remain the active learning work. Do not consider `ContextBudget::available_input()` alone to be enforcement.
- **Phase 3 / 3.10:** teach `AgentPaths`, `config.env` parsing, typed validation, defaults/environment precedence and daemon startup wiring. Test missing file, invalid tokens, permissions and working-directory independence.
- **Phase 4 / 4.2:** open `memory.db` at the locked path, handling migrations, permissions and errors without data loss.
- **Phase 7 / 7.1:** verify the user service starts with the same home regardless of process working directory, while socket files remain in `XDG_RUNTIME_DIR`.

Implementation, path creation, and passing tests have **not** been performed by this documentation update. Reconcile [ARCHITECTURE.md](ARCHITECTURE.md), [MEMORY.md](MEMORY.md), [ROADMAP.md](ROADMAP.md), [COURSE.md](COURSE.md), [../AGENTS.md](../AGENTS.md), and [../README.md](../README.md) with this decision.

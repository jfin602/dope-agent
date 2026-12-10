# Dope Agent: product roadmap

## Product goal

Build a general-purpose, local-first Linux assistant in Rust that stays available throughout the user's desktop session. A configurable global hotkey summons a small overlay for typed or spoken interaction. Dismissing it does not discard context. Users return minutes or days later without choosing a chat, starting a session or deciding what history to send to the model. They can explicitly inspect or recall past discussions, correct memory, request a fresh context or forget information.

The first supported environment is Linux Mint with X11/Cinnamon. Voice remains a first-version interface alongside text; hotkey-based activation comes before optional always-listening wake detection. No permanent transcript UI is required.

## Scope and milestones

All milestones below are target behavior unless explicitly marked implemented in [ARCHITECTURE.md](ARCHITECTURE.md). See [COURSE.md](COURSE.md) for individual lessons.

| Milestone | Deliverable | Gate |
| --- | --- | --- |
| M1: daemon foundation | CLI, user-service integration, IPC, logging, worker lifecycle | Foreground run and signal shutdown, ping, malformed requests and concurrent clients work |
| M2: conversation core | Local model adapter, shared memory, bounded context, request ordering and recoverable failures | Follow-ups across CLI calls work; prompt budgets hold; failed requests cannot corrupt history |
| M3: durable memory | Local database, migrations, retrieval, retention and user controls | Restart recall, inspection, correction, deletion and private turns pass deterministic checks |
| M4: autonomous context | Episode summaries, automatic topic switching, facts/preferences and idle consolidation | A → B → A resumes the right task; background work cannot starve interactive turns |
| M5: native actions | Time, open URL, save note, explicit confirmation and cancellation | Validated actions only; declined or malformed requests cause no side effects |
| M6: desktop assistant | Configurable hotkey, overlay, service installation, typed input and status | Summon/dismiss repeatedly without losing context; no terminal required |
| M7: voice and awareness | Bounded recording, local transcription and speech, mute/cancel, opt-in active-app context | Voice and text share memory; capture is visibly controlled; awareness remains disabled until enabled |
| M8: release qualification | End-to-end checks, installation, diagnostics and resource measurements | Fresh supported desktop setup passes the acceptance checklist below |

## Locked local filesystem decision

Use one persistent per-user agent home, `~/.config/dope-agent/`, for `config.env`, future `memory.db`, and reserved `logs/`. Keep the IPC socket/lock in `$XDG_RUNTIME_DIR` as transient runtime files. The home is not a task working directory. The layout is **decided but not yet implemented**; see [CONFIG.md](CONFIG.md) for path, privacy and rollout details.

## First-version boundaries

- One per-user daemon and local model endpoint. No remote memory service, mandatory cloud account, autonomous arbitrary shell or unattended state-changing actions.
- Persistent conversational memory is a first-class feature, with visible settings, bounded retention and a non-persistent mode; raw history is not a mandatory user interface.
- Typed actions are deliberately small. Model requests must be validated by Rust; actions that alter state or launch something require explicit approval.
- No background audio recording by default, no passive keylogging or blanket screen/file capture. Optional wake detection and richer observation are future work after privacy and resource controls.
- SQLite and keyword indexing are proposed initial storage/retrieval choices. Embeddings and semantic ranking can follow measured need; avoid adopting an external vector database or async runtime prematurely.
- Do not expand desktop support before the first Linux Mint/X11 workflow is stable.

## First-version acceptance

- Install on the supported desktop using documented steps, start at login, and stop or mute from user controls. Repeated hotkey invocations toggle the same overlay.
- Ask via text and via local voice, receive an answer, and dismiss the overlay. Follow-up context survives dismissal and daemon restart when persistence is enabled.
- Discuss topic A, switch to unrelated B, then resume A without selecting a chat. An unrelated request does not blindly receive all archived history.
- Recall a stored fact, inspect its source, correct it, forget it and verify it cannot be retrieved again. Private turns do not become durable records; disabled awareness captures nothing.
- Long conversations stay within configured context and storage limits; oversized requests get a useful error. A missing model, unavailable audio device or database problem does not silently destroy memory.
- Approve or deny each state-changing action; no unapproved side effects. Cancel a turn and return to a responsive idle state. Background consolidation yields to interactive requests and shutdown.
- Record test outcomes, idle RAM/CPU, request latency and prompt sizes on the target machine. Publish actual results rather than assumed performance. README documents configuration, service removal and data locations.

See [ARCHITECTURE.md](ARCHITECTURE.md) and [MEMORY.md](MEMORY.md) for implementation direction. Numeric latency targets, retention defaults and concrete UI/audio crates remain decisions for their corresponding lessons.

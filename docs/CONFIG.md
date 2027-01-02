# Agent home and configuration — locked decision

Status: **Approved architectural decision (2026-12-10)**. `AgentPaths` and optional `config.env` parsing are implemented in `src/config.rs`. New profiles enable the general SQLite store by default; an explicit `DOPE_MEMORY_ENABLED=false` keeps it off. The offline installer creates a bundled voice config for a new profile after payload validation; an existing config is never rewritten by installation. Optional file logs are not implemented.

The merged [project-knowledge source](tasks/mentor-mode/project-knowledge/qualification/06-integrated.md) retains this path contract: source fingerprints and unverified cited facts live only in the selected project's `projects/<stable-id>/memory.db`, while a disabled General store remains transient. Source v10→v11 migration was tested on disposable copies; no owner database or installed configuration was migrated by this merge. Selection grants and refresh state remain daemon RAM and restart in General.

## One persistent agent home

Dope Agent uses **one default persistent home directory** on the supported Linux Mint desktop:

```text
~/.config/dope-agent/
├── config.env       # Optional human- or desktop-edited settings
├── memory.db        # General assistant; created only when DOPE_MEMORY_ENABLED=true
├── projects/        # Created only by explicit project creation
│   └── <stable-id>/
│       ├── project.json  # Project registry metadata, NOT memory
│       └── memory.db     # This project's private SQLite brain
└── logs/            # Reserved for optional privacy-safe file logs
```

This deliberate product choice keeps settings, database and optional logs together rather than splitting them between `~/.config` and `~/.local/share`. It is a **per-user application home**, independent of the process's current working directory, shell launch location, project directory, or whichever task the assistant is performing. Do not infer this path from `std::env::current_dir()`. A future explicit override/profile feature may change the root, but no override mechanism is established yet.

`config.env` and the general `memory.db` are **separate files** with different lifecycles, housed under the same parent. Project brains have additional, separate physical `memory.db` files under `projects/<stable-id>/`, never in source working directories. Project creation explicitly consents to project persistence even if the general memory setting is disabled. See [PROJECTS.md](PROJECTS.md). Do not move configuration into SQLite just to eliminate a file, or write transcript records into the env file.

**Source-implemented chats:** [CHATS.md](CHATS.md) places chat metadata, completed transcripts and retention state inside each existing brain database; it adds no per-chat file or agent-home directory. The per-chat **Use saved memory** choice is distinct from `DOPE_MEMORY_ENABLED`: it controls what enters that chat's prompts and does not create or remove the General database. With General persistence off, General chats remain in bounded `:memory:` and disappear on restart; created project brains retain their own durable chat data. An explicit Markdown export goes only to the user-chosen destination and is an independent copy.

## Project-brain path policy (2026-12-27; registry implemented in main)

The integrated [project knowledge source](tasks/mentor-mode/project-knowledge/README.md) keeps source metadata and derived facts inside the existing `projects/<id>/memory.db`. Terminal readiness remains a session-only project/root/epoch grant after confirmed selection and sandbox preflight; it is not a persistent `config.env` switch. The [curated-document follow-up](tasks/mentor-mode/project-knowledge/07-curated-context.md) remains planned.

User-created projects are registered by stable opaque ID with metadata and their own SQLite store inside the same private agent home, under `projects/<id>/`. The project *working path* is different: it points to an explicitly selected external source directory, which must never contain the project's memory database. A DB filename never comes from the project name, shell cwd, or editable working path. Project rename leaves ID and DB unchanged. The registry validates private 0700 directories / 0600 files and rejects unsafe paths. Unregister preserves the entry for restore; separately confirmed deletion removes only an inactive private brain and never the source folder. Project creation opts into durable project memory independently of the general `DOPE_MEMORY_ENABLED` setting. Public selection, bounded file reads and selected-brain desktop UX are source-implemented; the tested native creation and selection flows passed with a disposable profile.

Internal routing now opens each registered project with the common engine and treats that project's persistence as enabled even when `DOPE_MEMORY_ENABLED=false` keeps General transient. The daemon starts in General on every restart. Public selection now requires an exact canonical-root confirmation and secure Linux file traversal. Desktop selection is source-connected and its exact-root confirmation passed on native Cinnamon/X11 with a disposable profile; the owner-installed core project lifecycle and General-store migration passed; live-model and installed diagnostic behavior remain open.

## Runtime files remain separate

The live IPC socket and its instance lock are **transient** and remain under `$XDG_RUNTIME_DIR`, not in the persistent home. Today's implementation uses `$XDG_RUNTIME_DIR/dope-agent.sock` and the related lock path. Do not change or silently migrate that location while implementing this directory decision.

The app may report to the systemd user journal as it does today; the `logs/` directory is a reserved future option, **not** a requirement to duplicate logs or create plaintext transcripts. Default logging must not include raw conversations, secrets, screenshots, clipboard content or private turns.

## Configuration contract

The [Mentor online research plan](tasks/mentor-mode/google-ai-overview-tool.md) requires an explicit, default-off owner opt-in before any question is sent to a permitted online source. Google's Search robots instructions block the proposed automated AI Overview route. No online-research setting or browser runtime exists in the current build; `config.env` does not enable this network access today.

The current loader reads a plain `KEY=VALUE` file named `config.env` **as data**, without shell execution or interpolation. Supported keys (illustrative values, not a claim about any loaded model):

```dotenv
DOPE_AGENT_MODEL=qwen3-0.6b
DOPE_AGENT_ENDPOINT=http://127.0.0.1:1234/v1/chat/completions
DOPE_CONTEXT_TOKENS=8192
DOPE_OUTPUT_TOKENS=512
DOPE_HEADROOM_TOKENS=512
DOPE_MEMORY_ENABLED=true
```

Current resolution: built-in defaults are overridden by values in `config.env`; the loader does **not** apply process-environment overrides for these settings. `DOPE_MEMORY_ENABLED` accepts only `true` or `false` and defaults to `true` for new profiles, as the owner confirmed on 2026-12-28. An existing explicit `DOPE_MEMORY_ENABLED=false` remains off. The loader validates keys, numeric values and the local HTTP endpoint at daemon startup. The built-in `8192` context setting is an estimate, not a detected or guaranteed model-server limit. Future environment override precedence remains an open decision.

Screen monitor permission is session scoped and starts **off on every daemon start**, including when an older config file contains `DOPE_SCREEN_MONITOR_ENABLED=true`. The legacy key is accepted for compatibility but cannot rearm capture. The main-window checkbox changes only the running daemon; Settings saves normalize the legacy key to `false`. Screen capture and derived storage still require their separate live grant checks.

`AgentPaths` in `src/config.rs` derives the persistent home and child paths from `HOME`; the runtime socket is resolved separately. Keep the simple parser unless a concrete feature needs more.

## Persistence and security

- Normal daemon startup does not create `config.env` or `logs/`. The offline installer creates `config.env` only for a new profile. Opening Settings is read-only; saving Settings creates `config.env` and the private application directory when needed. When memory is disabled, normal startup does not create `memory.db`; when enabled, it creates/opens the private store at startup. An existing `~/.config` parent is required for Settings saves.
- Restrict the persistent home and logs directory to the current user (target mode `0700`) and private files to the current user (target mode `0600`); validate ownership and unsafe filesystem substitutions at appropriate boundaries.
- The merged source uses context-engine schema version 11, adding validated project-source metadata to the version 10 exchange, evidence, correction and learning records. Recognized v1 and v10 stores migrate transactionally with IDs and content preserved; unknown or corrupt schemas are rejected without reset. The owner profile has not been migrated by this merge. See [MEMORY.md](MEMORY.md) for retention and migration details.
- `memory list [before-id]` and the popup inspector show ten records per page, newest first, with at most 48 bytes of each prompt/answer preview. `memory delete <id>` and popup deletion require user confirmation and the daemon's one-use approval. Deletion removes one complete row transactionally and rebuilds enabled working history from surviving saved pairs before another Ask. A missing ID is an error. With writes disabled, existing saved data can still be listed/deleted; a missing database reports an error and is never created by those commands. Disabled working history is not hydrated from storage.
- Deletion is a logical SQLite deletion, not guaranteed secure wiping of journal files, backups or filesystem remnants. Recognized migrations are transactional, but no automatic backup exists; preserve a separate private backup before a real-profile schema move. SQLite is not encryption.
- Never commit live `config.env`, `memory.db`, or log data. Provide an example config without secrets when implementing this feature, plus suitable ignore rules and a migration/backup story before supporting moves.
- MVP 3 introduced basic inspect/delete and bounded restore. The integrated context engine adds correction, private-turn isolation and per-kind retention; native and installed acceptance remain open.

## Course integration and verification

- **MVP 1:** use existing configuration and IPC while building the visible desktop slice. A model-server context limit still needs a real-model check.
- **MVP 3:** `MemoryStore::open_at` opens an existing private parent; when enabled, `open_for_paths` creates only the application directory at daemon startup. The store checks ownership, modes, path types, corruption and schema version without data loss. Completed successful exchanges are inserted and old complete rows pruned in one transaction. Startup restores the newest five; typed owner-only IPC supports bounded inspection and one-ID deletion with immediate working-context rebuild.
- **Later:** decide whether environment overrides are needed; verify service startup from any working directory and harden file ownership/permissions.

Automated tests and isolated qualification use temporary agent homes; the installed service was not replaced. See [ARCHITECTURE.md](ARCHITECTURE.md), [MEMORY.md](MEMORY.md), [ROADMAP.md](ROADMAP.md), [COURSE.md](COURSE.md), [../AGENTS.md](../AGENTS.md), and [../README.md](../README.md).

## MVP 4 voice configuration — P1–P6 source support

P1 extends the existing KEY=VALUE parser (no shell interpolation or executable config) with independent recognition and synthesis provider, model, endpoint and expected device settings, capture/playback device names and push-to-talk mode. Read-only startup configuration remains in the same agent home. The daemon and desktop each load a validated snapshot from the same private config. Speech failure does not disable text Ask.

The desktop **Settings** button edits microphone and speaker names, voice on/off, bundled Balanced versus external Voice Lab speech selection, external URLs, Alba/Anna, X11 voice hotkey, local reasoning model ID/URL, token budgets and configurable General memory. It shows daemon-observed speech status and selected exact model/voice, while a separate reasoning-server reachability check does not claim a model is loaded. A mixed legacy provider selection can be preserved. Switching to bundled speech leaves external URLs in config for an explicit return. Settings saves an owned regular `config.env` with mode `0600`, preserves comments and other lines, validates the complete config, and refuses to overwrite a file changed since Settings opened. Named devices must exist when saving with voice enabled; `default` does not prove a working microphone. In the installed app using the account's normal home and runtime, Save restarts only the `dope-agent` user service, then refreshes the desktop voice config/hotkey and observed status. Failed restart remains visible as saved but unapplied. A source-built or isolated client saves without restarting the installed service.

The composer model menu lists only LM Studio models with loaded instances, in the server's order, and selects the first one by default. It works in General and selected projects. A menu choice affects normal text or voice turns only; it does not rewrite `config.env`. Private turns retain the configured model. The menu refreshes when the desktop starts, after a Settings restart and every ten seconds while open; a still-loaded manual choice stays selected. If no model is loaded or the server is unavailable, the menu is empty; the provider reports a request error rather than loading a model automatically. The provider still decides whether the selected model supports images and tools.

C3 adds an explicit `DOPE_STT_PROVIDER=moonshine-native` selection for an asset-staged daemon. It uses the C1-pinned Moonshine files under the package root (the parent of `bin/dope-agent`) and the C2 private IPC; `DOPE_STT_ENDPOINT` is ignored for this selection. C5 loads the selected native worker during daemon startup and reports observed loading, ready, or unavailable with reason through `voice status`; a normal source build without staged assets reports unavailable. The native STT worker uses the same executable and a private inherited socketpair so a timed-out call can be reaped. Existing `voice-lab` configurations remain explicit and continue using their exact loopback endpoint.

The [example config](../config.env.example) uses the route and model IDs verified from the installed Voice Lab source and a live isolated Balanced load. Copy only the settings needed into the private `config.env`. Voice defaults off; set `DOPE_VOICE_ENABLED=true` only when the speech service has been deliberately started and loaded. The P1 CLI supports `voice status` and a bounded fixture-only `voice probe <mono-16k-pcm16.wav>`; it does not open the microphone or play audio. P2 capture and P3 completed-answer playback passed their gates by owner acceptance. P4 voice turns opt into bounded SSE streaming; its isolated live gate passed with `DOPE_STREAM_REASONING_EFFORT=none`. See the qualification receipts for evidence and limits.

~~~dotenv
DOPE_VOICE_ENABLED=false
DOPE_VOICE_MODE=push-to-talk
DOPE_STT_PROVIDER=voice-lab
DOPE_STT_MODEL=Moonshine English Small Streaming
DOPE_STT_DEVICE=cpu
DOPE_STT_ENDPOINT=http://127.0.0.1:8765/api/transcribe
DOPE_TTS_PROVIDER=voice-lab
DOPE_TTS_MODEL=english_18m_2026-10
DOPE_TTS_DEVICE=cpu
DOPE_TTS_ENDPOINT=http://127.0.0.1:8765/api/tts
DOPE_TTS_VOICE=alba
DOPE_TTS_SPEED=1.0
DOPE_AUDIO_INPUT=default
DOPE_AUDIO_OUTPUT=default
# DOPE_VOICE_HOTKEY=Super+Shift+keycode:74
~~~

Voice is the product's primary interface, but microphone activation is explicit. Settings are requests, not proof of loaded model or device; show verified identity and mismatch or unavailable states. Prefer CPU STT/TTS to preserve GPU resources, then measure on target hardware.

The installed Voice Lab server is the HTTP provider for both STT and Pocket synthesis, so `DOPE_TTS_PROVIDER=voice-lab` is required by the P1 parser; `pocket-tts` identifies the model within that server, not a separate HTTP provider. The routes above were observed at port 8765 in an isolated process; change both URLs if the service is explicitly configured at another port. `DOPE_STT_DEVICE=cpu` and `DOPE_TTS_DEVICE=cpu` express the required runtime identity but do not instruct a remote service to move a loaded model. The verified server startup forces CPU and checks Pocket placement; `voice status` reports configuration, not live loaded identity. Only `alba` and `anna` and speed `1.0` are supported for Pocket. P2 uses `DOPE_AUDIO_INPUT` with `parec`; P3 uses `DOPE_AUDIO_OUTPUT` with `pacat`. `default` selects the current PipeWire/PulseAudio default source or sink.

The voice hotkey defaults off. On Cinnamon/X11, set `DOPE_VOICE_HOTKEY` to one physical keycode (`keycode:8` through `keycode:255`) with optional `Shift`, `Ctrl`/`Control`, `Alt`, or `Super` modifiers separated by `+`; `off` disables it. The commented example is Super+Shift+F8 on the inspected keyboard (`xmodmap -pk` showed F8 at keycode 74); check the keycode and conflicts on your keyboard. Caps Lock and Num Lock do not disable the binding. Start a new desktop client after editing the config. A conflicting X11 grab reports “Voice hotkey unavailable” in the window; the Slint hold control remains available. The hotkey is not a Cinnamon command shortcut: it observes key-down and key-up while the desktop client runs. A quick tap shows the window, or hides it when already focused, without starting capture; hold for at least 300 ms to speak, then release to finish. While voice mode is muted, it only shows the window and focuses the prompt. Do not assign the same chord to a Cinnamon launcher, because its grab would conflict. Voice is still disabled unless `DOPE_VOICE_ENABLED=true`.

Owner-controlled Voice Lab startup from the inspected installation: run `/home/jfin/dev/llm-zone/voice-lab/scripts/run.sh` from its project directory, then send `curl -fsS -X POST http://127.0.0.1:8765/api/load -H 'Content-Type: application/json' -d '{"config":"balanced"}'`. Confirm the returned Moonshine/Pocket identities before enabling voice. Start and load the selected local LLM separately. The agent never starts, downloads, reloads or stops either model service. An installed user service keeps its own config snapshot until restarted; for isolated source tests use a separate temporary home and runtime directory.

For the locally verified LM Studio Gemma 4 OpenAI-compatible endpoint, optional `DOPE_STREAM_REASONING_EFFORT=none` disables model reasoning on tool-free streaming turns and permits early speech: the first complete sentence, then two-sentence chunks where size permits. The default is `default`, which sends no reasoning override and waits for the verified final answer before speech. Only `default` and `none` are accepted; tool-bearing rounds never receive this override, and another endpoint may reject it. An isolated live run with the model default repeatedly exhausted 512–800 output tokens on reasoning, so use the explicit setting when testing that pairing.

F3 adds one internal recovery attempt after a confirmed output-limit (`length`) ending. If the original output reserve is below 1024 tokens, the retry uses 1024 only when the full request still fits the configured context and headroom and at least 120 seconds remain in a 240-second turn deadline. Each provider request remains limited to 120 seconds. No retry follows emitted answer deltas, an open/write approval outcome, cancellation or transport uncertainty. The original request and completed read/inspect results are reused; an incomplete exchange is never saved. This applies to text and streaming Ask without changing the installed configuration or silently selecting `none`.

The owner-authorized loaded `gemma-4-a4b-98e-v7-coderx-it` completed the bounded F3 probe at 598 total tokens (367 reasoning) with a 1024 cap; the same question hit `length` at 512. A separate reasoning-budget field had no effect on that endpoint, so application requests use only the total output cap. This is a measured allowance, not a guarantee for every question/model. See the [F3 receipt](tasks/c-fluid-speech/qualification/F3-reasoning-and-recovery.md) for exact evidence and qualification status.

Existing installations retain text-only behavior while voice is disabled or unconfigured. The parser accepts only exact loopback HTTP routes with explicit ports and rejects credentials, query, fragment, unsupported provider/model/device/voice/speed, and incomplete enabled settings. The HTTP client rejects redirects. Requests and responses have byte and time limits. There is no cloud fallback, model download or automatic service start. Voice Lab's existing `/api/tts` writes one shared generated WAV slot, so synthesis must be serialized and the service should be dedicated to this client until a request-scoped response exists. Keep the configured General memory choice unchanged. [VOICE.md](VOICE.md) and [P1](tasks/mvp4/01-runtime-and-config.md) define the gate.

### Offline bundled Balanced defaults and settings

The [offline package](tasks/c-managed-tts/06-installer-and-settings.md) validates the C1 manifest before switching a versioned install under `~/.local/share/dope-agent/`. For a new profile only, it writes `DOPE_VOICE_ENABLED=true`, `DOPE_STT_PROVIDER=moonshine-native`, `DOPE_TTS_PROVIDER=pocket-native`, the exact Moonshine/Pocket model IDs, CPU, Alba and speed 1.0. This enables capability, not microphone capture; the control must be held. An existing `config.env` is not modified, so an explicit `false`, external endpoints, chosen devices and other settings survive upgrades. `DOPE_TTS_ENDPOINT` is unused in managed mode and preserved for external selection. Missing or altered assets report unavailable, without provider substitution. The package installs a launcher and user unit but does not restart or enable it automatically. The locked agent home and opt-in SQLite policy are unchanged.

## MVP 5 selected context settings contract (source integrated; live qualification open)

Keep `config.env` outside memory and use `DOPE_MEMORY_ENABLED=true` for new profiles while honoring an existing explicit `false`. False means the same context engine operates on bounded SQLite `:memory:`; it does not create or hydrate `memory.db`. True opens the private persistent database, with transactional v1 migration. Explicit inspection/deletion of existing saved records while disabled remains possible without creating a database or hydrating normal context. A private chat uses isolated transient context and never feeds normal history, retrieval, jobs or durable logs.

Chat transcripts retain at most 500 completed turns per brain by default. `DOPE_TRANSCRIPT_TURN_LIMIT` accepts 10 through 500; a lower configured limit does not remove existing turns. The shared context store also caps document payloads at 112 MiB per brain. A full store refuses the next transcript save and labels the delivered answer **Not saved**; it does not silently prune older chats. The chat status reports turn usage and gaps. Archive retains a transcript, clearing working context excludes older turns from prompts while retaining them, and deleting a chat removes its database records and dependent retrieval. SQLite journals, filesystem snapshots and exported files may retain earlier bytes outside this logical deletion; deletion is not cryptographic erasure. A private chat holds at most 16 turns in RAM and ends on close, chat/brain switch or daemon restart.

Observation controls remain separate from saved General memory: capture and interpretation storage default off and require explicit runtime grants. Raw frames are bounded RAM only; raw audio remains transient. Do not persist clipboard data, credentials or arbitrary files automatically. The [context contract](CONTEXT.md) governs scope, freshness, scheduler and revocation. Native screen and installed-service acceptance remain open.

## Future companion settings (MVP 7–8; proposals only)

Keep the single agent home and existing runtime socket. A future optional `~/.config/dope-agent/companions/` directory may hold deliberately installed local packs. Creating it must **never** create `memory.db` or turn on persistence. These are sample keys **not accepted by the current parser**:

```dotenv
DOPE_COMPANION_MODE=hotkey-only  # persistent | hotkey-only | background-only
DOPE_COMPANION_PACK=builtin/default
DOPE_COMPANION_SCALE=1.0
DOPE_COMPANION_OPACITY=1.0
DOPE_COMPANION_ANIMATION_RATE=1.0
DOPE_COMPANION_MONITOR=pointer
DOPE_COMPANION_POSITION=bottom-left
DOPE_COMPANION_ALWAYS_ON_TOP=false
DOPE_COMPANION_STICKY=false
DOPE_COMPANION_CLICK_THROUGH=false
```

Companion summon, voice capture and full settings window remain separate user controls. Slint popup Pin and Sticky remain independent; qualify native overlay behavior and hotkey key-up/conflicts before locking config. Validate settings and pack IDs/paths before persistence; the future companion's settings lifecycle is undecided. A manifest never supplies model credentials, prompts, script execution, network destinations, action grants or memory permissions. [COMPANIONS.md](COMPANIONS.md) details the planned security and authoring model.

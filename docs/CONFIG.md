# Agent home and configuration — locked decision

Status: **Approved architectural decision (2026-12-10)**. `AgentPaths` and optional `config.env` parsing are implemented in `src/config.rs`. New profiles enable the general SQLite store by default; an explicit `DOPE_MEMORY_ENABLED=false` keeps it off. The offline installer creates a bundled voice config for a new profile after payload validation; an existing config is never rewritten by installation. Optional file logs are not implemented.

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

## Project-brain path policy (2026-12-27; registry implemented in Mentor integration branch)

User-created projects are registered by stable opaque ID with metadata and their own SQLite store inside the same private agent home, under `projects/<id>/`. The project *working path* is different: it points to an explicitly selected external source directory, which must never contain the project's memory database. A DB filename never comes from the project name, shell cwd, or editable working path. Project rename leaves ID and DB unchanged. The registry validates private 0700 directories / 0600 files and rejects unsafe paths. Unregister preserves the entry for restore; separately confirmed deletion removes only an inactive private brain and never the source folder. Project creation opts into durable project memory independently of the general `DOPE_MEMORY_ENABLED` setting. Public selection and bounded file reads are source-implemented; selected-brain desktop UX remains a subsequent Mentor task.

Internal routing now opens each registered project with the common engine and treats that project's persistence as enabled even when `DOPE_MEMORY_ENABLED=false` keeps General transient. The daemon starts in General on every restart. Public selection now requires an exact canonical-root confirmation and secure Linux file traversal. Desktop selection and native qualification remain pending.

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
DOPE_MEMORY_ENABLED=true
```

Current resolution: built-in defaults are overridden by values in `config.env`; the loader does **not** apply process-environment overrides for these settings. `DOPE_MEMORY_ENABLED` accepts only `true` or `false` and defaults to `true` for a new profile. An existing explicit `false` remains off across installation; the user can switch it on in desktop Settings or set `DOPE_MEMORY_ENABLED=true` in `~/.config/dope-agent/config.env` and restart the daemon. The loader validates keys, numeric values and the local HTTP endpoint at daemon startup. The built-in `8192` context setting is an estimate, not a detected or guaranteed model-server limit. Future environment override precedence remains an open decision.

The desktop model selector supplies an optional override for one normal request; it does not edit `config.env` or change the daemon's configured default. Image attachments require the configured model and its live image-capability proof.

`AgentPaths` in `src/config.rs` derives the persistent home and child paths from `HOME`; the runtime socket is resolved separately. Keep the simple parser unless a concrete feature needs more.

## Persistence and security

- Normal daemon startup does not create `config.env` or `logs/`. The offline installer creates `config.env` only for a new profile. Opening Settings is read-only; saving Settings creates `config.env` and the private application directory when needed. When memory is disabled, normal startup does not create `memory.db`; when enabled, it creates/opens the private store at startup. An existing `~/.config` parent is required for Settings saves.
- Restrict the persistent home and logs directory to the current user (target mode `0700`) and private files to the current user (target mode `0600`); validate ownership and unsafe filesystem substitutions at appropriate boundaries.
- The current schema is version 8: bounded exchange, correction and derived JSON payloads, relational provenance and consumed-source markers, stable nonreused IDs, UTC creation time and `tool_backed` markers. Accepted version-5/6/7 files upgrade transactionally; v1, unknown and corrupt files are rejected without reset. At most 500 exchanges and 128 corrections are retained. A correction expires after 730 days and its claim is limited to 2,048 UTF-8 bytes. Request and final-answer limits are 4,096 and 32,768 bytes; an encoded exchange payload is limited to 40,960 bytes. All document payloads together are limited to 16 MiB before a write commits. This is a logical payload budget, not a physical limit on SQLite pages, indexes, journal files or backups.
- `memory list [before-id]` and the popup inspector show ten documents per page, newest first, including superseded and expired records with source ID, revision and lifecycle. Previews are at most 48 bytes per text field. `memory search <words...>` returns up to eight eligible active matches. `memory correct <id> <revision> <claim...>` and the popup correction control require the current source ID and revision; the replacement becomes a new attributable document and the old claim leaves active recall. `memory delete <id>` and popup deletion require user confirmation and the daemon's one-use same-socket approval. Forget removes the named document and dependent corrections transactionally; the next Ask reads surviving documents directly. A missing ID is an error. With persistence disabled, these current controls address the active transient engine and never open a saved disk store. Stack 4 P5 implements a separate explicit owner target to inspect/delete an existing dormant memory.db without creating a file, enabling ordinary writes or silently targeting disk from active :memory: clear; it requires exact target confirmation and same-user approval.
- Deletion is a logical SQLite deletion, not guaranteed secure wiping of journal files, backups or filesystem remnants. No automatic backup exists; accepted version-5/6/7 migrations are transactional. Preserve a separate backup before an authorized move of the owner store. SQLite is not encryption.
- Never commit live `config.env`, `memory.db`, or log data. Provide an example config without secrets when implementing this feature, plus suitable ignore rules and a migration/backup story before supporting moves.
- Stack 1 includes explicit one-turn private mode. Stack 2 adds eligible search, explicit correction, owner inspection/forget and bounded on-demand activity routing. The latter is read-only and holds no separate topic store. Stack 3 adds live, restart-off observation permission/status and transient on-demand capture in source. Stack 4 source-qualifies separate restart-off interpretation-storage consent, derived retention and a fixture-only consolidation unit; Stack 5 connects text-only consolidation to the daemon, while native observation scheduling and production Settling recovery remain open.

## Course integration and verification

- **MVP 1:** use existing configuration and IPC while building the visible desktop slice. A model-server context limit still needs a real-model check.
- **MVP 3 (historical):** the former `MemoryStore` provided v1 transcript storage and five-pair restore. Its receipts describe that source revision.
- **MVP 5 Stack 1:** `ContextEngine` validates a fresh version-5 store, rejects legacy files unchanged, uses the same schema in `:memory:` when disabled, and owns all normal exchange records. Typed owner-only IPC supports private text/streamed turns and bounded inspect/forget.
- **Later:** decide whether environment overrides are needed; verify service startup from any working directory and harden file ownership/permissions.

Automated tests and isolated qualification use temporary agent homes; the installed service was not replaced. See [ARCHITECTURE.md](ARCHITECTURE.md), [MEMORY.md](MEMORY.md), [ROADMAP.md](ROADMAP.md), [COURSE.md](COURSE.md), [../AGENTS.md](../AGENTS.md), and [../README.md](../README.md).

## MVP 4 voice configuration — P1–P6 source support

P1 extends the existing KEY=VALUE parser (no shell interpolation or executable config) with independent recognition and synthesis provider, model, endpoint and expected device settings, capture/playback device names and push-to-talk mode. Read-only startup configuration remains in the same agent home. The daemon and desktop each load a validated snapshot from the same private config. Speech failure does not disable text Ask.

The desktop **Settings** button edits microphone and speaker names, voice on/off, bundled Balanced versus external Voice Lab speech selection, external URLs, Alba/Anna, X11 voice hotkey, local reasoning model ID/URL, token budgets and local saved memory. The memory switch appears near the top of Settings and defaults on for a new profile; an existing explicit off choice is preserved. It shows daemon-observed speech status and selected exact model/voice, while a separate reasoning-server reachability check does not claim a model is loaded. A mixed legacy provider selection can be preserved. Switching to bundled speech leaves external URLs in config for an explicit return. Settings saves an owned regular `config.env` with mode `0600`, preserves comments and other lines, validates the complete config, and refuses to overwrite a file changed since Settings opened. Named devices must exist when saving with voice enabled; `default` does not prove a working microphone. In the installed app using the account's normal home and runtime, Save restarts only the `dope-agent` user service, then refreshes the desktop voice config/hotkey and observed status. Failed restart remains visible as saved but unapplied. A source-built or isolated client saves without restarting the installed service.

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

The voice hotkey defaults off. On Cinnamon/X11, set `DOPE_VOICE_HOTKEY` to one physical keycode (`keycode:8` through `keycode:255`) with optional `Shift`, `Ctrl`/`Control`, `Alt`, or `Super` modifiers separated by `+`; `off` disables it. The commented example is Super+Shift+F8 on the inspected keyboard (`xmodmap -pk` showed F8 at keycode 74); check the keycode and conflicts on your keyboard. Caps Lock and Num Lock do not disable the binding. Start a new desktop client after editing the config. A conflicting X11 grab reports “Voice hotkey unavailable” in the window; the Slint hold control and existing summon shortcut remain available. The hotkey is not a Cinnamon command shortcut: it observes key-down and key-up while the desktop client runs. Key-down shows or raises an unfocused window immediately. A shorter tap hides an already focused window, preserving its position for the next summon; a hold of at least 300 ms keeps it open and starts microphone capture. Voice is still disabled unless `DOPE_VOICE_ENABLED=true`.

Owner-controlled Voice Lab startup from the inspected installation: run `/home/jfin/dev/llm-zone/voice-lab/scripts/run.sh` from its project directory, then send `curl -fsS -X POST http://127.0.0.1:8765/api/load -H 'Content-Type: application/json' -d '{"config":"balanced"}'`. Confirm the returned Moonshine/Pocket identities before enabling voice. Start and load the selected local LLM separately. The agent never starts, downloads, reloads or stops either model service. An installed user service keeps its own config snapshot until restarted; for isolated source tests use a separate temporary home and runtime directory.

For the locally verified LM Studio Gemma 4 OpenAI-compatible endpoint, optional `DOPE_STREAM_REASONING_EFFORT=none` disables model reasoning on tool-free streaming turns and permits early speech: the first complete sentence, then two-sentence chunks where size permits. The default is `default`, which sends no reasoning override and waits for the verified final answer before speech. Only `default` and `none` are accepted; tool-bearing rounds never receive this override, and another endpoint may reject it. An isolated live run with the model default repeatedly exhausted 512–800 output tokens on reasoning, so use the explicit setting when testing that pairing.

F3 adds one internal recovery attempt after a confirmed output-limit (`length`) ending. If the original output reserve is below 1024 tokens, the retry uses 1024 only when the full request still fits the configured context and headroom and at least 120 seconds remain in a 240-second turn deadline. Each provider request remains limited to 120 seconds. No retry follows emitted answer deltas, an open/write approval outcome, cancellation or transport uncertainty. The original request and completed read/inspect results are reused; an incomplete exchange is never saved. This applies to text and streaming Ask without changing the installed configuration or silently selecting `none`.

The owner-authorized loaded `gemma-4-a4b-98e-v7-coderx-it` completed the bounded F3 probe at 598 total tokens (367 reasoning) with a 1024 cap; the same question hit `length` at 512. A separate reasoning-budget field had no effect on that endpoint, so application requests use only the total output cap. This is a measured allowance, not a guarantee for every question/model. See the [F3 receipt](tasks/c-fluid-speech/qualification/F3-reasoning-and-recovery.md) for exact evidence and qualification status.

F3 adds one internal recovery attempt after a confirmed output-limit (`length`) ending. If the original output reserve is below 1024 tokens, the retry uses 1024 only when the full request still fits the configured context and headroom and at least 120 seconds remain in a 240-second turn deadline. Each provider request remains limited to 120 seconds. No retry follows emitted answer deltas, an open/write approval outcome, cancellation or transport uncertainty. The original request and completed read/inspect results are reused; an incomplete exchange is never saved. This applies to text and streaming Ask without changing the installed configuration or silently selecting `none`.

The owner-authorized loaded `gemma-4-a4b-98e-v7-coderx-it` completed the bounded F3 probe at 598 total tokens (367 reasoning) with a 1024 cap; the same question hit `length` at 512. A separate reasoning-budget field had no effect on that endpoint, so application requests use only the total output cap. This is a measured allowance, not a guarantee for every question/model. See the [F3 receipt](tasks/c-fluid-speech/qualification/F3-reasoning-and-recovery.md) for exact evidence and qualification status.

Existing installations retain text-only behavior while voice is disabled or unconfigured. The parser accepts only exact loopback HTTP routes with explicit ports and rejects credentials, query, fragment, unsupported provider/model/device/voice/speed, and incomplete enabled settings. The HTTP client rejects redirects. Requests and responses have byte and time limits. There is no cloud fallback, model download or automatic service start. Voice Lab's existing `/api/tts` writes one shared generated WAV slot, so synthesis must be serialized and the service should be dedicated to this client until a request-scoped response exists. Keep the saved-memory choice independent of voice. [VOICE.md](VOICE.md) and [P1](tasks/mvp4/01-runtime-and-config.md) define the gate.

### Offline bundled Balanced defaults and settings

The [offline package](tasks/c-managed-tts/06-installer-and-settings.md) validates the C1 manifest before switching a versioned install under `~/.local/share/dope-agent/`. For a new profile only, it writes `DOPE_MEMORY_ENABLED=true`, `DOPE_VOICE_ENABLED=true`, `DOPE_STT_PROVIDER=moonshine-native`, `DOPE_TTS_PROVIDER=pocket-native`, the exact Moonshine/Pocket model IDs, CPU, Alba and speed 1.0. This enables capability, not microphone capture; the control must be held. An existing `config.env` is not modified, so an explicit `false`, external endpoints, chosen devices and other settings survive upgrades. `DOPE_TTS_ENDPOINT` is unused in managed mode and preserved for external selection. Missing or altered assets report unavailable, without provider substitution. The package installs a launcher and user unit but does not restart or enable it automatically. The locked agent home and saved-memory choice are unchanged by an upgrade.

## MVP 5 selected context settings contract (Stack 5 partial source qualification)

Keep `config.env` outside memory. `DOPE_MEMORY_ENABLED=true` is the default for a new profile and opens only a validated new-schema private database. An explicit false choice means the same context engine operates on bounded SQLite `:memory:`; it does not create or hydrate `memory.db`. An existing v1 file is rejected unchanged until a separately authorized operator action retires it; no v1 migration or legacy inspect/delete compatibility is required. A private turn uses isolated transient context and never feeds normal history, retrieval, jobs or durable logs.

Settings presents **Memory enabled** and **Screen monitor** checkboxes; Screen monitor is the only checkbox in the main composer area and updates the same saved setting with an automatic installed-service restart. New profiles default to memory on and screen off. `DOPE_MEMORY_ENABLED` selects the persistent store or transient SQLite. `DOPE_SCREEN_MONITOR_ENABLED` allows bounded periodic full-display X11 sampling after Settings is saved and the daemon restarts; no window ID, timed grant or second storage prompt is needed. Private turns and raw screenshots never enter memory. Normal questions use the same saved context path regardless of wording; recent eligible display descriptions and episodes can enter as uncertain background evidence. The screen capture timer defaults to 15 seconds (range 2–3600). The context compaction timer defaults to 300 seconds (range 60–86400). With memory on, changed screen samples can become bounded uncertain records describing application, focus, action, visual cues and possible continuity after synthetic vision proof. The request includes up to three recent same-grant observations as untrusted hints and scales the full-display image to the input budget. The compaction timer groups current-grant observations into durable episodes and attempts one text-only memory proposal while idle. Background model work runs only when the exact loaded provider advertises at least two parallel requests; otherwise the saved timers continue without model interpretation. Stack 3–5 receipts describe the earlier selected-window design and remain historical evidence. See [CONTEXT.md](CONTEXT.md).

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

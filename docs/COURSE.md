# Learn Rust by building Dope Agent

The learner writes the application. The instructor explains concepts, supplies one small exercise and hints, reviews the attempt and verifies outcomes before proceeding. Do not copy a finished implementation. [ROADMAP.md](ROADMAP.md) defines the product; [ARCHITECTURE.md](ARCHITECTURE.md) and [MEMORY.md](MEMORY.md) define design constraints.

## Project Mentor Mode course extension (owner-selected 2026-12-27)

The owner selected a [ready diagnostics and project knowledge follow-up](tasks/mentor-mode/project-knowledge/README.md) on 2026-12-30. Its source implementation is merged, but it does not advance the historical learner checkpoint or count as a learner-written exercise. Curated logical `PROJECT.md` and `MEMORY.md` remain [07 follow-up work](tasks/mentor-mode/project-knowledge/07-curated-context.md).

The follow-up also plans independent idle text consolidation with Screen monitor off. Each project SQLite brain holds a bounded logical `PROJECT.md`, and General's separate brain holds a logical `MEMORY.md`; only the active brain's document renders into its turns. Authorized source-code and documentation reads can support project facts; source revision checks and regular claim review keep the project model current. No extra files are created. These are planned design requirements, not accepted learner exercises or implemented source behavior.

[PROJECTS.md](PROJECTS.md) and [MENTOR.md](MENTOR.md) define automatic instructor behavior upon selecting a named project, its dedicated SQLite brain, top-row Slint Projects page and sandboxed terminal diagnostics. The original [implementation prompt stack](tasks/mentor-mode/README.md) is integrated in `main`, with partial qualification; source-qualified registry, management UI, routing, trusted teaching prompt and owner-authored learning notes do not pass learner exercises or all native/live gates. Both project text and streamed voice use the same selected-project teaching policy in source. User-reported checkpoints remain unverified until an actual learner result is checked. Keep the existing Rust learner checkpoint and historical lesson gates unchanged; do not treat an unrun follow-up stack as progress. Project memory uses the shared MVP 5 context-engine implementation with strict per-brain isolation, not a competing memory subsystem.

The separately authorized [project knowledge follow-up](tasks/mentor-mode/project-knowledge/qualification/06-integrated.md) adds source-checked docs, unverified cited facts and visible owner controls. Its source and disposable native checks are not learner attempts or a live-model/installed pass. Resume learner-written exercises at **MVP 4.1 — Voice configuration and runtime connectivity**.

## Current checkpoint and next task

Historical lessons 3.4–3.7 introduced bounded prompt selection without truncating the latest request. Stack 1 now builds each prompt from up to sixteen engine-owned exchange documents; `src/context/agent_context.rs` is only a per-turn formatter. Request construction and provider HTTP remain in `src/inference/request.rs` and `src/inference/provider.rs`. These source observations do not retroactively pass learner exercises. Historical progress remains recorded below.

**Current desktop source:** MVP 1.1–1.6 features are present. The Slint window submits Ask over IPC on one worker, shows explicit request states, has a borderless drag header, independent Pin and X11 Sticky controls, one-time bottom-left positioning, and single-instance show-only activation; X hides the window. The earlier MVP 1 pass had 31 passing tests; MVP 2 had 60. In a source-build Cinnamon/X11 check, the header dragged, Pin/Sticky states were independent, Sticky remained visible on Workspace 2, disabling it restored normal workspace behavior, and hide/reopen retained the desktop process and restored both hints. Live model response in the desktop, slow/failing request interaction, and an actual key-driven capture still need acceptance. **MVP 1 is not yet fully accepted.**

The current source window additionally has Mini and Extended frame sizes, a composer model selector, mute, and a file or image picker. Their restoration is maintenance under owner direction, not a learner exercise pass. An isolated X11 size toggle passed; live controls and installed acceptance remain open.

The user explicitly authorized Codex to complete MVP 2 implementation. The code for lessons **2.1–2.6 is present in source**; these were completed as an authorized implementation task, not retroactive learner attempts. Automated checks and focused tests passed. An isolated LM Studio run demonstrated selected README read, system inspection, denied write and approved temporary-file write. An approved external launch and the Slint graphical path/approval flow still require acceptance, so full desktop qualification is **open**. See [TOOLS.md](TOOLS.md).

**Historical learner checkpoint: MVP 4.1 — Voice configuration and runtime connectivity.** The owner reports MVP 4 complete and separately authorized MVP 5 Stack 2 implementation. The earlier MVP 4 P1–P6 source implementation was separately authorized and is recorded in [MVP 4 qualification](tasks/mvp4/qualification/orchestration-progress.md); this does not retroactively mark learner exercises passed. The user separately authorized Codex to complete MVP 3: private versioned schema, opt-in atomic storage, bounded startup restore, and user-controlled inspection/deletion at `~/.config/dope-agent/memory.db`. Isolated source-built daemon restart, mock-provider prompt capture, a live LM Studio Ask/save, and a Mint/X11 popup inspect/cancel/delete smoke check support the basic MVP 3 gate. The installed daemon/desktop, live-model recall after restart, and actual installed shortcut remain unqualified. There is no mandatory chat selector.

**Separate transcript implementation:** the owner approved [named chats and Idea Miner Markdown export](CHATS.md) on 2026-12-31 and separately authorized the [01–07 stack](tasks/chats/README.md). Its source is merged into `main`; isolated fixture and limited disposable UI checks do not pass a learner exercise or change the historical MVP 4.1 checkpoint. Loaded-model, physical voice, owner-profile and installed acceptance remain open. Future learner work still follows the one-exercise-at-a-time teaching contract.

**Separate live turn presentation implementation:** The owner authorized the [three-boundary stack](tasks/live-turn-presentation/README.md) after its preparation. The source groups each visible request, collapsible Working section and final answer, with ordered, payload-free activity events; the [receipts](tasks/live-turn-presentation/qualification/) record source, fixture and limited disposable Slint checks. Interactive native, loaded-model, physical voice, owner-profile and installed acceptance remain open. This separately authorized work does not pass a learner exercise or advance the historical MVP 4.1 checkpoint.

**MVP 5 Stacks 1–4 source and Stack 5 partial boundary:** the owner separately authorized each whole-stack run after clarifying that v1 saved entries are disposable. [Qualification receipts](tasks/mvp5/qualification/) record the fresh schema, single normal authority, private turns, eligible retrieval, owner controls, read-only activity projection and on-demand screen-intent source path. This is implementation evidence, not a learner exercise pass or a live/installed acceptance claim. Stack 4 P1–P8 have source receipts. Stack 5 connected text-only consolidation, added bounded X11 transport and derived recall, but left native observation disconnected at that checkpoint. Later full-display monitor work connected background observation and timed compaction behind a provider-capacity gate. A subsequent source change adds structured application, focus, action, cues and continuity with at most three recent same-grant observations as hints; its live quality and installed acceptance remain open. The historical learner checkpoint remains unchanged.

The current owner direction simplifies Settings to Memory enabled and Screen monitor checkboxes. The new screen path samples bounded full-display X11 frames on a configurable timer and takes a fresh frame for eligible questions. The selected-window exercises and receipts remain historical; this source change does not pass a learner lesson or the real-provider and installed gates. The source now starts timed maintenance, subject to its provider-capacity gate; project text consolidation and the curated views above remain planned, and live behavior remains unqualified.

The owner selected [bundled Balanced voice](tasks/mvp4/bundled-balanced-voice.md) as an additional MVP 4 distribution follow-up. This documentation decision does not implement a lesson, accept P7, or advance the learner checkpoint. Keep release packaging, daemon-owned speech lifecycle, settings migration and installed clean-profile qualification as separate future exercises or separately authorized maintenance tasks.

**Historical MVP 3.1 completed under direct authorization:** the former `src/memory.rs` and `if persistable && config.memory_enabled` code implemented v1 storage. Those source anchors were retired by MVP 5 Stack 1; its original receipt remains evidence for that revision. Current anchors: [`src/context/engine.rs`](../src/context/engine.rs) (Ctrl+F `pub(crate) fn commit_exchange`) and [`src/inference/mod.rs`](../src/inference/mod.rs) (Ctrl+F `if persistable`). The owner later requested default-on saved memory for new profiles; no Stack 1 tests used the real agent home.

## Lesson format

Every lesson has one practical feature, exact files, a Rust concept, one bounded exercise, hints, and an observable check. Keep the CLI/daemon runnable at each step. Use `cargo check` and targeted tests for meaningful behavior or safety boundaries; do not build redundant mock suites for simple UI wiring. Record actual results before advancing. A real-model/desktop smoke test is separate from source checks.

## Locked filesystem decision (teach incrementally)

The persistent agent home is `~/.config/dope-agent/`, with a readable `config.env`, default-on private `memory.db`, and reserved `logs/` in **one directory**. `AgentPaths` and config parsing exist in `src/config.rs`; the SQLite disk store is opened at startup unless `DOPE_MEMORY_ENABLED=false` is explicitly set. The Unix socket remains in `$XDG_RUNTIME_DIR`. See [CONFIG.md](CONFIG.md).

## Feature-first MVP lessons

MVP 2 rows record source work completed under the user's explicit Task 2 authorization. MVP 3 stages were separately authorized and completed as scoped implementation tasks; future rows remain **one learner exercise each**, not permission for the instructor to implement them. The existing CLI must keep working. Slint stays the UI; [TOOLS.md](TOOLS.md) is the tool contract. Avoid a standalone CPU-parallelism command and avoid implementing future lessons early.

| Lesson and visible outcome | Rust concept; exact files | Bounded learner exercise and hint | Acceptance check |
| --- | --- | --- | --- |
| **MVP 1.1 — show a Slint window** | GUI markup, modules, build scripts, `Result`; `src/main.rs`, `src/desktop/mod.rs`, `ui/assistant.slint`, `build.rs`, `Cargo.toml` | Add `desktop` CLI command and basic Slint window with heading and text field. Add compatible `slint`/`slint-build` dependencies, no IPC yet. | `cargo run -- desktop` displays a window on Mint/X11; closing works; existing CLI commands still build. Implemented in source. |
| **MVP 1.2 — ask in the same window** | callbacks, ownership, IPC, UI-thread boundaries; `src/desktop/mod.rs`, `ui/assistant.slint`, `src/ipc.rs` | Send text through the typed IPC Ask path on a worker thread; render reply/error in the Slint window via UI-safe dispatch. | Live daemon/model yields a visible reply without another dialog; errors are shown clearly. |
| **MVP 1.3 — borderless, movable and pinnable** | Slint window properties, coordinates and state; `ui/assistant.slint`, `src/desktop/mod.rs` | Add `no-frame` and `WindowMoveArea` header, place in the bottom-left usable corner on X11, and provide user-controlled `always-on-top` Pin. | Window is frameless, drags from header, starts at the corner, and Pin toggles. These interactions were checked in the source build on one Cinnamon/X11 monitor. |
| **MVP 1.4 — hotkey summons one assistant** | process lifetime, single-instance behavior; `src/desktop/mod.rs`, `src/main.rs` | Historical exercise: bind Cinnamon custom shortcut to the desktop command and reuse one process. The current voice key supersedes the Cinnamon launcher. | Historical summon/dismiss/reopen behavior was implemented; current activation is show-only and only X hides the window. |
| **MVP 1.5 — Sticky across workspaces** | X11 window-manager state and native boundary; `src/desktop/mod.rs`, `src/desktop/x11_sticky.rs` | Implemented in source as a separate toggle; no Wayland guarantee. | Independent states and Workspace 2 visibility checked in a source build on Cinnamon/X11; installed build awaits requalification. |
| **MVP 1.6 — responsive popup** | threads, event-loop messages, failure state; `src/desktop/mod.rs`, `ui/assistant.slint` | Implemented in source with one in-flight request and late-result guard. | Source checks pass; slow Ask and live error UI still need manual acceptance. |
| **MVP 2.1 — structured provider responses** | Serde types, enums, optional fields; `src/inference/provider.rs` | Parse assistant text or structured `tool_calls` (ID, function name, JSON-encoded argument string) and test one of each; no execution or IPC changes yet. | Implemented in source; structured-call and text fixtures pass. Not a learner-submitted pass. |
| **MVP 2.2 — authorized file read** | File I/O, paths, `Result`, explicit grants; new `src/tools/read.rs` when needed | Implement a real bounded read of one explicitly user-approved file; reject unapproved/invalid/special files and oversized output. | Implemented in source; unauthorized-path tests and live selected README heading passed. |
| **MVP 2.3 — read-enabled agent loop** | Loop, ownership and budget; `src/inference/mod.rs`, `request.rs` and minimal dispatcher | Advertise `read`, validate structured call, return a matching tool result, call the model again and produce final text with bounded ephemeral tool context. | Implemented in source; mock loop and live README heading passed; earlier model failures remain recorded. |
| **MVP 2.4 — inspect** | Platform APIs, compact structured results; new tool handler as needed | Add one useful read-only Linux/desktop inspection operation behind `inspect`; active-app data requires opt-in. | Implemented in source; live memory/disk report and focused tests passed. |
| **MVP 2.5 — approved open/write** | Validation, confirmation state, filesystem/process APIs; `src/desktop/mod.rs`, IPC and handlers as needed | Add `open` for validated URLs/apps and `write` for approved files/notes, with exact-action confirmation and replay protection. | Implemented in source; denial/expiry/mismatch tests and live denied/approved temporary write passed. Approved launch and post-fix repeated desktop turns await acceptance. |
| **MVP 2.6 — multi-tool qualification** | Sequential tool operations, error handling, limits | Complete one useful multi-tool task and test malformed calls, unknown names, budget/round caps, denial, model incompatibility and failure reporting. | Implemented in source; multi-round pairing and limits tested. Broader live tool-chain reliability remains open. |
| **MVP 3.1 — Persistent SQLite Memory** | SQLite transactions, ownership, paths; `src/config.rs`, `src/inference/mod.rs`, `src/memory.rs` | Schema/open and opt-in atomic write stages completed under direct authorization. | Isolated test DB and successful pair gates passed by automated tests; live installed-daemon acceptance remains open. |
| **MVP 3.2 — restart recall** | query ordering and bounded collections; `src/memory.rs`, `src/context/agent_context.rs`, `src/agent.rs` | Load recent successful exchanges on startup into the existing bounded working context. | Implemented in source under direct authorization; isolated close/open tests and a source-built daemon restart with a mock provider passed. Installed daemon and live-model recall remain unqualified. |
| **MVP 3.3 — inspect and delete** | typed commands, SQL deletion, error handling; `src/memory.rs`, `src/protocol.rs`, `src/desktop/mod.rs` | Expose basic list and delete controls with clear success/error feedback. | Implemented under direct authorization. Isolated CLI/daemon deletion stayed absent in immediate and restarted model prompts; source-built Mint/X11 popup inspect, cancel and confirmed delete passed. Installed build remains unqualified. |
| **MVP 4.1 — Voice configuration and runtime connectivity** | typed config, Result, HTTP validation; src/config.rs, src/voice/ | Inventory installed speech services, verify actual routes/model IDs, implement configurable bounded adapters and text fallback. | Real local STT/TTS fixture probes and invalid-config tests; no guessed endpoint. |
| **MVP 4.2 — Voice interaction state machine** | enums, ownership, generation IDs; src/voice/, src/desktop/mod.rs | Model capture, transcription, thinking, speaking, error, approval and cancellation states. | Transitions and stale-event tests. |
| **MVP 4.3 — Native microphone capture** | callbacks, bounded buffers, RAII; src/voice/ | Capture only while explicitly held; convert to validated mono PCM WAV. | Mic released on stop/error; no disk audio. |
| **MVP 4.4 — Moonshine transcription** | HTTP, Serde, errors; src/voice/ | Send bounded final WAV using the verified local provider. | Known speech returns a final transcript; empty/late result never sends. |
| **MVP 4.5 — Pocket TTS playback** | audio decoding, worker ownership; src/voice/ | Synthesize verified text locally and play a bounded WAV/audio format. | Audible fixture; stop/error releases resources. |
| **MVP 4.6 — Complete push-to-talk conversation** | channels, existing IPC; src/desktop/, src/voice/ | Release sends exactly one Ask; voice and text share history and approvals. | Live two-turn conversation with text fallback. |
| **MVP 4.7 — Streaming LLM inference and IPC** | incremental SSE parsing, framed events; src/inference/, src/ipc.rs, src/protocol.rs | Add opt-in events with IDs and bounded framing, retaining legacy clients and tool parsing. | Fragmented/malformed/terminal stream and legacy tests. |
| **MVP 4.8 — Incremental answer-phrase synthesis** | bounded queues, backpressure; src/voice/ | Queue only positively classified speakable answer text; final-only fallback. | No reasoning/tool speech; stale queue cleared. |
| **MVP 4.9 — Interruption and cancellation** | atomics, turn lifecycle; src/inference/, src/ipc.rs, src/voice/ | Stop local audio and cancel exact turn; distinguish provider settlement and prevent replay. | No stale commit, false idle or duplicate effects; queued next turn progresses. |
| **MVP 4.10 — Global hotkey integration** | desktop events, lifecycle; src/desktop/ | Verify that one configured key shows/focuses the window and starts capture on key-down, releases on key-up, and never hides the window; X remains the close control. | Real hotkey works without always-on mic. |
| **MVP 4.11 — Runtime lifecycle and resource management** | threads, cleanup, timing; src/voice/ | Reuse warm local services without taking ownership of unrelated processes. | Idle/active resource metrics; shutdown releases owned resources. |
| **MVP 4.12 — Voice qualification** | instrumentation and regression tests | Run ordered real-device and local-model acceptance with isolated data. | Record warm/cold timing, accuracy, cancellation, privacy and failures. |

## MVP 5 — unified context engine lessons (historical course map)

The separate [Mentor online research plan](tasks/mentor-mode/google-ai-overview-tool.md) does not add a learner exercise or change the current MVP 4.1 checkpoint. Its implementation and qualification require a later, explicit task.

Preserve historical accepted lesson checkpoints without treating them as a stop on a separately authorized MVP 5 stack run. Each exercise has a runnable acceptance check. Stacks 1–4 have accepted source boundaries; the invoked [Stack 5 orchestrator](tasks/mvp5/stacks/05-integrated-qualification/ORCHESTRATOR.md) grants one P1–P10 sequence when invoked, with external evidence kept separate. See [the task stack](tasks/mvp5/README.md).

| Lesson | Rust concept | Observable check |
| --- | --- | --- |
| 5.1 Fresh document model and legacy-file rejection | Enums, Serde, transactions | New schema opens safely; old files remain untouched; failed creation rolls back |
| 5.2 One context authority | Ownership, encapsulation | Same text/voice path, memory on/off parity; no separate history |
| 5.3 Structured indexes and FTS5 | SQL, parameters, index consistency | Exact and lexical recall; deletion updates index |
| 5.4 Ranked retrieval and snapshots | Iterators, sorting, token budgets | Relevant old evidence fits; latest request intact |
| 5.5 Living activity context | State, time, versioning | A → B → A recall; observations remain distinct from inferred intent |
| 5.6 Permissioned capture | Native X11 APIs, bounded buffers | Disabled captures nothing; revoke invalidates pending data |
| 5.7 Multimodal provider | Typed request content, encoding | Real local Gemma identifies supplied synthetic screen evidence |
| 5.8 Event-driven observation | Threads, channels, cancellation | Coalesced changes, interactive priority, stale results rejected |
| 5.9 Episodic consolidation | Provenance, transactions, revisions | Derived claims retain evidence; corrected/forgotten facts not resurrected |
| 5.10 Privacy and retention controls | Authorization, integrity | Inspect/search, correct, forget, pause/private and storage bounds |
| 5.11 Qualification | Fixtures, measurement | Recall, screen grounding, voice latency, restart and resource gates |

Minimum privacy, source eligibility, revocation and deletion safeguards must precede capture and automatic derived writes; 5.10 completes the full controls, not their first enforcement.

The Stack 2 implementation order puts minimum correction and owner forget controls before the read-only living-activity projection. This is an implementation dependency within MVP 5; the historical lesson numbers above are unchanged. See [Stack 2 prompts](tasks/mvp5/stacks/02-useful-recall/README.md).

## Future companion lessons (after MVP 6; not implemented)

These are future learner exercises, **not authorization** to code or claims of completion. Keep archived Phase 7/8 numbers below as historical curriculum, not current milestone IDs. Stack 5 is adjudicated PARTIAL; remaining native, provider, physical voice, installed and measurement gates need separately named live scope. See [COMPANIONS.md](COMPANIONS.md).

| Lesson | Rust concept and user-visible feature | Acceptance |
| --- | --- | --- |
| **MVP 7.1 — companion state adapter** | Enums, IDs, bounded channels: map verified voice and turn events to visual states. | No stale, misleading or privileged animation state. |
| **MVP 7.2 — transparent Slint/X11 pet** | Native window boundaries, rendering: one default creature. | Transparent/click-through, focus, drag, Pin/Sticky, monitors qualified on Mint/X11. |
| **MVP 7.3 — presence and hotkeys** | Lifecycle and ownership: persistent, hotkey-only or background-only; separate full GUI. | Hide/restore never stops daemon, changes memory or activates microphone. |
| **MVP 7.4 — pet qualification** | Timing/resource measurements and errors: verified voice-synchronized animations. | Actual text/voice/approval behavior and idle/active resource receipts. |
| **MVP 8.1 — pack loader** | Serde, paths and I/O safety: manifest, validated image/audio assets. | Valid pack loads; malicious/oversized/path-escaping packs rejected. |
| **MVP 8.2 — customization kit** | Local file management/preview UI: built-in choices, import/select/remove and image-generation prompt kit. | No recompilation required; all functions work offline. |
| **MVP 9.1 — community boundary** | Network trust design: licensing, consent, integrity and reporting. | Reviewed threat model before site implementation. |
| **MVP 9.2 — jfin.dev sharing** | Opt-in publishing, gallery preview, safe validated download/install. | Rights/attribution, moderation, removal and offline fallback qualified. |

## Historical coursework and post-MVP backlog

The following tables preserve the previous detailed curriculum and its historical numbering. Some rows are already implemented in source, some need verification, and many are deferred. Do not run them in order before MVP 1.1.

### Historical checkpoints through 3.3

| Checkpoint | Source evidence / Rust concepts | Review check |
| --- | --- | --- |
| 1.x Foundation | CLI and modules, Cargo, String, borrowing, Result, match; `examples/ownership.rs`, `examples/error_handling.rs`, `examples/file_io.rs` | Explain ownership/error propagation; run help/version |
| 2.x Daemon and IPC | `src/agent.rs`, `src/ipc.rs`, `src/protocol.rs`, `src/logging.rs`; threads, Arc, atomics, Drop, Unix sockets, Serde | Ping, uptime, malformed requests, worker cap, shutdown and restart |
| 3.1–3.3 Local model and working conversation | Ask, shared `Arc<Mutex<_>>`, `Vec<ChatMessage>`, blocking reqwest | Live two-Ask recall requires model evidence; opt-in restart recall is covered by isolated source tests |

### Archived Phase 3 — finish the working conversation

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 3.4 Separate conversation from HTTP | Move history operations into an independently testable module; modules, visibility, structs and borrowing | Fake messages verify ordering and successful-pair behavior without a live model |
| 3.5 Cap recent history | Preserve system and latest user message; trim whole old pairs; Vec/VecDeque, iterators, ownership | Hundreds of turns cannot grow active history without bound |
| 3.6 Build a context budget | Introduce explicit input/output/headroom configuration and conservative estimator; pure functions, integer arithmetic | Small/large/Unicode fixtures fit or return explicit oversize errors; no latest prompt truncation |
| 3.7 Make model requests testable | Isolate provider and configuration; dependency injection, traits when justified, serde and Result | Mock HTTP or fake adapter verifies prompt, timeout and invalid responses |
| 3.8 Order turns without holding memory lock across inference | Dedicated coordinator/queue or equivalent; channels, Arc, Mutex, thread ownership and backpressure | Concurrent asks have defined ordering; ping remains responsive; no network I/O under memory lock |
| 3.9 Harden transport and failures | Define delivery/failure behavior, bounded IPC framing, coherent timeouts and help output; IO and tests | Oversize response, provider failure and disconnection are recoverable; no false success or partial pair |
| 3.10 Configuration and diagnostics | Implement `AgentPaths` and `config.env` in the locked single persistent home; explicit local endpoint/model/budget, env overrides, typed validation and redacted logs | Invalid/missing config, permissions and launch-directory independence tested; ask config documented; no running model required |

### Archived Phase 4 — durable memory

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 4.1 Define memory records | Turn IDs, timestamps, roles and persistence policy; enums, structs and invariants | Deterministic ordering and invalid states rejected |
| 4.2 Open a local store | Proposed SQLite via rusqlite at the locked `~/.config/dope-agent/memory.db`; Result, paths, permissions, migrations | New/existing test DB open at isolated agent home; bad path fails clearly; no separate data root |
| 4.3 Persist a successful exchange | Parameterized SQL and transaction boundaries; ownership and error propagation | Both messages saved or neither; failed/cancelled request not saved as success |
| 4.4 Restore bounded history | Query recent authorized records; iterators, conversion, Result | New daemon instance recalls synthetic fact; prompt remains bounded |
| 4.5 Inspect and explicit remember | Add typed IPC memory operations; enums and tests | User can list/search records and explicitly save a fact |
| 4.6 Correct and forget | Supersede values, delete dependencies and invalidate caches; transactions | Old fact cannot return after correction/forget or restart |
| 4.7 Private and disabled persistence | Policy checked at ingestion/retrieval; enum states and negative tests | Private turn absent from disk, logs, later prompts and maintenance |
| 4.8 Retention and limits | Configurable expiry and storage budget; time arithmetic and cleanup | Old records expire safely; storage failures surface rather than wipe data |

### Archived Phase 5 — independent context management

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 5.1 Topic records | Stable topic IDs and active/suspended states; enums and collections | Multiple topics persist without user chat selection |
| 5.2 Explicit fresh/resume | Deterministic routing controls; parsing and state machines | Fresh context differs from forgetting; resume loads correct thread |
| 5.3 Keyword retrieval | Indexed SQL then FTS5; ranking and escaping query inputs | Relevant facts/episodes retrieved, unrelated ones omitted |
| 5.4 Automatic topic routing | Lexical signals, ambiguity handling; scoring and pure functions | A → B → A fixture resumes A; ambiguous references do not invent context |
| 5.5 Episodic summaries | Structured summary proposal with source IDs; serde validation, versioning | Summary retains decisions/open tasks; bad or stale proposals rejected |
| 5.6 Semantic facts | Explicit vs inferred facts, provenance, correction; enums and validation | Facts persist with source/uncertainty; model guesses not asserted as truth |
| 5.7 Idle maintenance queue | Bounded jobs, priority, cancellation between units; channels, worker lifecycle, RAII | Interactive work wins; retries/shutdown safe; no memory lock across inference |
| 5.8 Derived index invalidation | Versioned jobs, deletion/correction propagation; transactions and race tests | Forgotten data cannot be recreated by queued stale work |
| 5.9 Recall benchmark | Synthetic topics/facts, metrics, optional local embeddings experiment; traits and tests | Compare keyword recall/latency; adopt embeddings only with measured benefit |
| 5.10 Context inspector | Report topic, source IDs, inclusion reasons and budgets; typed diagnostics | Inspect what was sent without exposing private content by default |

### Archived Phase 6 — safe native actions

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 6.1 Typed action proposals | Enum for time, open URL, save note; serde and match | Unknown/malformed actions fail closed |
| 6.2 Read-only action | Time query; Result and platform API boundaries | Correct result; errors recover |
| 6.3 Confirmation policy | Pending action ID, expiry and approval state; ownership and state machines | Denial, expiry and replay have no side effects |
| 6.4 Execute approved actions | Validate URL scheme and restrict note destination; filesystem/process APIs | Approved operations succeed; path traversal and shell injection rejected |
| 6.5 Integrate model proposals | Separate action data from conversational text; validation and cancellation | Model cannot self-authorize; ordinary chat works |

### Archived Phase 7 — desktop assistant

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 7.1 Installable user service | Track systemd unit and install/remove instructions; process lifecycle | Starts at login; logs/status/stop work without terminal |
| 7.2 Global hotkey | Configurable X11/Cinnamon binding; events and process boundaries | One key shows the window and starts hold-to-talk; X hides it; conflicts reported |
| 7.3 Minimal overlay | Select lightweight toolkit after a prototype; UI state and event loop | Overlay opens/dismisses; no mandatory chat list |
| 7.4 Text input and replies | Share daemon IPC; channels and UI-thread ownership | UI remains responsive during inference; dismissal keeps context |
| 7.5 Status and cancellation | Request IDs, state enum, cancel control; concurrency | Cancel or bounded late-result discard returns UI to idle; do not claim provider stopped if it did not |
| 7.6 Memory controls in overlay | Expose inspect/correct/forget/private/mute settings | User can manage memory explicitly without managing chat sessions |

### Archived Phase 8 — voice and environment

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 8.1 Record on demand | Bounded mic capture; buffers, RAII and cleanup | One hotkey-triggered sample ends; no raw audio retained by default |
| 8.2 Local speech-to-text | Adapter and error handling; subprocess/stream lifecycle | Transcript visible; missing tool recoverable |
| 8.3 Local text-to-speech | Synthesis and playback; resource ownership | Reply audible; cancellation and device errors handled |
| 8.4 Unified voice turn | Connect capture, STT, coordinator, TTS; state transitions | Voice and text share memory; mute/cancel work |
| 8.5 Opt-in active app | Minimal desktop adapter, permissions and transient data | Disabled captures nothing; enabled app context helps without persistent surveillance |
| 8.6 Environment policy tests | Revoke permissions, expire data, delimit untrusted input | No unauthorized observation or prompt-policy override |

### Archived Phase 9 — qualify the product

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 9.1 Fault and recovery drills | Fake provider, storage corruption, concurrent IPC, shutdown; integration tests | Expected errors leave daemon recoverable; no silent data loss |
| 9.2 Measure resource use | Idle CPU/RAM, prompt size, request latency, maintenance impact; measurement | Reproducible baseline and bottlenecks documented |
| 9.3 Fresh-install acceptance | Service, hotkey, overlay, voice, memory and action acceptance | All roadmap gates tested on Linux Mint/X11 |
| 9.4 Release and review | README, configuration/retention/data removal docs, dependency review; cargo tooling | Repeatable installation and removal, verified checks, learner explains design |

Additional deferred topics: wake-word detection, broader computer automation, richer opt-in desktop integrations, other desktops/Wayland and speculative async infrastructure. Streaming is required in MVP 4; semantic retrieval is core MVP 5 work. Revisit remaining optional topics after measured need.

## Forward milestones and implementation prompts

MVP 5 teaches the fresh unified SQLite context engine, safe legacy-file rejection, FTS5, ranking, bounded evidence injection, activity routing, permissioned desktop capture, multimodal requests, prioritized observation, provenance, corrections, privacy/retention and consolidation. See [CONTEXT.md](CONTEXT.md) and [the MVP 5 prompt stack](tasks/mvp5/README.md). MVP 6 measures the four core principles using a reproducible general-assistant benchmark; MVP 7 covers the animated pet, MVP 8 safe local companion packs and authoring kits, and MVP 9 optional sharing through jfin.dev. Broader bounded computer actions remain optional later work; desktop grounding is core MVP 5. Historical coursework and MVP 1–3 acceptance records remain intact. [MVP 4 prompt stack](tasks/mvp4/README.md) groups the 12 lessons into seven ordered implementation tasks. P1–P6 source was implemented under the later owner orchestrator and is recorded in qualification receipts; no learner-written lesson pass is implied. Start at 4.1 if learning manually.

The separately requested [parallel Mentor provisional experiment](tasks/mentor-mode/qualification/11-parallel-provisional-2026-12-29.md) does not change the historical MVP 4.1 learner checkpoint or count as a learner-written exercise. It remains disabled pending live and installed qualification.

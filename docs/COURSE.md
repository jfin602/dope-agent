# Learn Rust by building Dope Agent

The learner writes the application. The instructor explains concepts, supplies one small exercise and hints, reviews the attempt and verifies outcomes before proceeding. Do not copy a finished implementation. [ROADMAP.md](ROADMAP.md) defines the product; [ARCHITECTURE.md](ARCHITECTURE.md) and [MEMORY.md](MEMORY.md) define design constraints.

## Current checkpoint: 3.3

Source baseline: [commit 5c2b807](https://github.com/jfin602/dope-agent/commit/5c2b807c35c6a93488ff15383c5d20c04d3ae4d2), titled 3.3. The earlier curriculum was a generic 17-lesson outline, but the actual program took a daemon-first path. The sequence below follows that implementation instead of restarting at a hello-world app. Existing examples remain available for practice. Implemented means visible in source, not that the instructor ran the checks or that the learner has formally passed them.

| Checkpoint | Source evidence / Rust concepts | Review check |
| --- | --- | --- |
| 1.x Foundation | CLI and modules, Cargo, String, borrowing, Result, match; examples/ownership.rs, error_handling.rs and file_io.rs | Explain ownership/error propagation; run help/version |
| 2.x Daemon and IPC | agent.rs, ipc.rs, protocol.rs, logging.rs; threads, Arc, atomics, Drop, Unix sockets, Serde, tests; IPC examples | Ping, uptime, malformed requests, worker cap, shutdown and restart |
| 3.1–3.3 Local model and working conversation | Model request code (now in inference/), Ask, shared OnceLock/Mutex, Vec of ChatMessage, reqwest blocking, error propagation | Ask twice with a synthetic fact; observe recall while daemon lives; restart demonstrates current memory loss; inspect outbound request in a fake provider before claiming deterministic recall |

These are reconstructed milestone groups, not a retroactive claim about the exact original sublesson numbering or pass status. Preserve the learner's existing 3.3 checkpoint. Start at 3.4 unless a baseline gate fails; fix only what is necessary first.

## Lesson format

Every lesson: goal, relevant file(s), Rust idea, one bounded task, hints, acceptance checks and learner explanation. Keep changes small; use targeted cargo test, cargo check and make verify as appropriate. The instructor records actual results and next lesson after the learner completes the gate. Do not advance based on code presence alone. Each phase ends with a working vertical slice. Use fake providers for behavior tests and real model smoke tests separately.

## Locked filesystem decision (teach incrementally)

The future persistent agent home is `~/.config/dope-agent/`, with `config.env`, later `memory.db`, and reserved `logs/` in **one directory**. The existing Unix socket remains in `$XDG_RUNTIME_DIR`; task working directories do not influence agent-home discovery. This is a documented decision, not a completed feature; see [CONFIG.md](CONFIG.md). Continue the present context-budget exercises without creating the DB or a file-log subsystem ahead of their lessons.

## Phase 3 — finish the working conversation

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 3.4 Separate conversation from HTTP | Move history operations into an independently testable module; modules, visibility, structs and borrowing | Fake messages verify ordering and successful-pair behavior without a live model |
| 3.5 Cap recent history | Preserve system and latest user message; trim whole old pairs; Vec/VecDeque, iterators, ownership | Hundreds of turns cannot grow active history without bound |
| 3.6 Build a context budget | Introduce explicit input/output/headroom configuration and conservative estimator; pure functions, integer arithmetic | Small/large/Unicode fixtures fit or return explicit oversize errors; no latest prompt truncation |
| 3.7 Make model requests testable | Isolate provider and configuration; dependency injection, traits when justified, serde and Result | Mock HTTP or fake adapter verifies prompt, timeout and invalid responses |
| 3.8 Order turns without holding memory lock across inference | Dedicated coordinator/queue or equivalent; channels, Arc, Mutex, thread ownership and backpressure | Concurrent asks have defined ordering; ping remains responsive; no network I/O under memory lock |
| 3.9 Harden transport and failures | Define delivery/failure behavior, bounded IPC framing, coherent timeouts and help output; IO and tests | Oversize response, provider failure and disconnection are recoverable; no false success or partial pair |
| 3.10 Configuration and diagnostics | Implement `AgentPaths` and `config.env` in the locked single persistent home; explicit local endpoint/model/budget, env overrides, typed validation and redacted logs | Invalid/missing config, permissions and launch-directory independence tested; ask config documented; no running model required |

## Phase 4 — durable memory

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

## Phase 5 — independent context management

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

## Phase 6 — safe native actions

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 6.1 Typed action proposals | Enum for time, open URL, save note; serde and match | Unknown/malformed actions fail closed |
| 6.2 Read-only action | Time query; Result and platform API boundaries | Correct result; errors recover |
| 6.3 Confirmation policy | Pending action ID, expiry and approval state; ownership and state machines | Denial, expiry and replay have no side effects |
| 6.4 Execute approved actions | Validate URL scheme and restrict note destination; filesystem/process APIs | Approved operations succeed; path traversal and shell injection rejected |
| 6.5 Integrate model proposals | Separate action data from conversational text; validation and cancellation | Model cannot self-authorize; ordinary chat works |

## Phase 7 — desktop assistant

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 7.1 Installable user service | Track systemd unit and install/remove instructions; process lifecycle | Starts at login; logs/status/stop work without terminal |
| 7.2 Global hotkey | Configurable X11/Cinnamon binding; events and process boundaries | Same hotkey summons/toggles one assistant; conflicts reported |
| 7.3 Minimal overlay | Select lightweight toolkit after a prototype; UI state and event loop | Overlay opens/dismisses; no mandatory chat list |
| 7.4 Text input and replies | Share daemon IPC; channels and UI-thread ownership | UI remains responsive during inference; dismissal keeps context |
| 7.5 Status and cancellation | Request IDs, state enum, cancel control; concurrency | Cancel or bounded late-result discard returns UI to idle; do not claim provider stopped if it did not |
| 7.6 Memory controls in overlay | Expose inspect/correct/forget/private/mute settings | User can manage memory explicitly without managing chat sessions |

## Phase 8 — voice and environment

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 8.1 Record on demand | Bounded mic capture; buffers, RAII and cleanup | One hotkey-triggered sample ends; no raw audio retained by default |
| 8.2 Local speech-to-text | Adapter and error handling; subprocess/stream lifecycle | Transcript visible; missing tool recoverable |
| 8.3 Local text-to-speech | Synthesis and playback; resource ownership | Reply audible; cancellation and device errors handled |
| 8.4 Unified voice turn | Connect capture, STT, coordinator, TTS; state transitions | Voice and text share memory; mute/cancel work |
| 8.5 Opt-in active app | Minimal desktop adapter, permissions and transient data | Disabled captures nothing; enabled app context helps without persistent surveillance |
| 8.6 Environment policy tests | Revoke permissions, expire data, delimit untrusted input | No unauthorized observation or prompt-policy override |

## Phase 9 — qualify the product

| Lesson | Build / learn | Done when |
| --- | --- | --- |
| 9.1 Fault and recovery drills | Fake provider, storage corruption, concurrent IPC, shutdown; integration tests | Expected errors leave daemon recoverable; no silent data loss |
| 9.2 Measure resource use | Idle CPU/RAM, prompt size, request latency, maintenance impact; measurement | Reproducible baseline and bottlenecks documented |
| 9.3 Fresh-install acceptance | Service, hotkey, overlay, voice, memory and action acceptance | All roadmap gates tested on Linux Mint/X11 |
| 9.4 Release and review | README, configuration/retention/data removal docs, dependency review; cargo tooling | Repeatable installation and removal, verified checks, learner explains design |

Optional post-release lessons: wake-word detection, richer opt-in desktop integrations, other desktops/Wayland, streaming or async transport, and more advanced semantic retrieval. Do not implement these ahead of first-version acceptance.

## Next exercise: 3.4 — separate conversation from HTTP

Read src/context/agent_context.rs and src/inference/mod.rs. Identify what belongs to chat history and what belongs to HTTP. Explain why AgentContext owns a Vec and why build_prompt returns selected messages. Move only the history types and behavior into a module with a minimal API (choose its name yourself); keep the existing wire format and daemon behavior. Do not add a database, new dependency or topic routing yet.

Write focused tests for the initial system message, building a prompt without mutating stored messages, and appending a successful pair in order. Use cargo test and cargo check; then smoke-test two CLI asks if the model is available. Show the instructor your diff, test output and your explanation before advancing to 3.5. Bounded history is deliberately the next exercise, and restart-safe storage begins in Phase 4.

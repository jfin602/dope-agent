# System architecture

Status: proposed target architecture. Current source behavior and planned design are distinguished below.

## Source baseline

| File | Responsibility today |
| --- | --- |
| src/main.rs | CLI argument dispatch and exit codes |
| src/agent.rs | Daemon polling loop, signal flag, heartbeat, shutdown |
| src/ipc.rs | Unix socket in XDG_RUNTIME_DIR, single-instance lock, newline JSON framing, up to eight worker threads, cleanup and tests |
| src/protocol.rs | Serde request/response enums and round-trip tests |
| src/commands.rs | CLI response display, help and version output |
| src/context/ | In-memory conversation, prompt selection and context budget |
| src/inference/ | Request JSON, blocking reqwest provider call, response validation and shared OnceLock/Mutex conversation lock |
| src/config.rs | Agent home paths and daemon-startup model, endpoint and budget configuration |
| src/logging.rs | tracing and environment-filtered log output |
| Makefile | Build, verify, deploy and service/journal commands |

The working history is a Vec of messages seeded with a system prompt. Each request builds a bounded prompt containing the system message, complete latest user message and newest consecutive historical exchanges that fit. Prompt construction does not mutate stored history. Inference holds the shared conversation lock during blocking HTTP, then adds the user/assistant pair only after a nonempty successful response. History is lost on process exit; there is no database, topic routing or async runtime. Configuration is loaded once at daemon startup and shared with IPC workers. The existing worker cap is eight, IPC frame cap is 4096 bytes (both directions), model HTTP timeout is 120 seconds, and Ask client read timeout is 150 seconds. A blocking inference may serialize other asks or delay shutdown. A large response may fail IPC after the model exchange has already been recorded. No unit file is tracked. These are follow-up lesson items, not edits to implementation here.

## Target boundaries

```text
CLI / hotkey / overlay / voice
               |
         typed local IPC
               |
       daemon / turn coordinator
        |        |           |
        |        |           +-- action policy + executor
        |        +-- context builder <--> memory service/store
        |                  ^                    |
        |                  |              idle maintenance
        |            permitted environment     |
        +-- model provider <--------------------+
```

Clients do not own conversation state. One logical turn coordinator validates requests, assigns IDs and orders interactive turns; diagnostics remain independently responsive. The context builder returns a bounded immutable snapshot, the model adapter consumes that snapshot, and the coordinator validates and commits outcomes. No shared memory mutex or database transaction should be held across model/network calls. An ordered queue or dedicated worker using channels is a natural next step from the current thread-based approach; Tokio is optional later if justified, not a requirement.

The memory service manages storage, retrieval and mutation policies described in [MEMORY.md](MEMORY.md). Maintenance uses a bounded lower-priority queue; defer or stop between units when an interactive turn arrives. If a provider cannot interrupt active inference, do not promise preemption: bound maintenance jobs and postpone model-based consolidation during active use. Keep shutdown and queue backpressure explicit.

## Planned module evolution

Keep existing working modules until a lesson needs to split them. A possible eventual shape:

```text
src/
  main.rs, agent.rs, commands.rs, ipc.rs, protocol.rs
  inference/ (request, provider and orchestration)
  memory/    (types, store, retrieval, consolidation)
  context/   (builder, budget, topics)
  actions/   (typed requests, policy, executor)
  desktop/   (hotkey, overlay, environment adapter)
  voice/     (capture, transcription, synthesis)
  config.rs, logging.rs
```

Use concrete structs and functions first. Introduce a small store or provider trait when substituting fake implementations for tests makes it useful. Choose dependencies only as each exercise requires. Prefer dependency injection over additional global state.

## Runtime and permissions

The persistent home layout is an **approved design**, not implemented path resolution, file creation, a database, or a config loader. See [CONFIG.md](CONFIG.md) for the authoritative contract and rollout checkpoints.


- Run as the current user, not root. Keep IPC in a user-owned private runtime directory; enforce socket permissions and validate peer identity as appropriate. Treat even same-user model and IPC inputs as untrusted; never equate a request with action authorization.
- **Locked filesystem decision:** one per-user persistent agent home at `~/.config/dope-agent/`, containing separate `config.env`, future `memory.db`, and an optional `logs/` folder. This intentionally co-locates configuration and durable data, rather than using separate XDG config/data roots. Resolve independently of the process/task working directory. The existing socket/lock remain transient under `$XDG_RUNTIME_DIR`; see [CONFIG.md](CONFIG.md). Use restrictive permissions and no prompt/secret logging by default. SQLite is not encryption; document local threats, backup and deletion limits.
- Local endpoint and model settings belong to explicit configuration; no remote fallback without opt-in. Distinguish IPC failure, provider failure, model response validation, storage failure and action denial.
- Overlay reflects idle, listening, thinking, speaking, muted, cancelled and error states. Dismissal is presentation-only, not memory reset or microphone authorization. Route voice transcription through the same turn path as typed input.
- Desktop environment observations are transient, permission-scoped data, not instructions; do not treat website text, files or model output as trusted system policy.

## Verification

Every lesson should maintain a runnable CLI until the desktop is available. Use deterministic fixtures for context assembly, a fake model or local mock HTTP endpoint, temporary isolated storage and Unix sockets, and tests for restart, failure, concurrent turns, cancellation and deletion. Use a real local model and supported desktop for separate smoke tests; model output variability is not a substitute for deterministic contract tests. Track prompt size, storage size and interactive latency, including maintenance contention. See [COURSE.md](COURSE.md) for gates.

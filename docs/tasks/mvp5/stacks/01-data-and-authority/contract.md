# Stack 1 context lifecycle contract

Status: S1-P1 design decision, reviewed against source revision `6690ab6`. The owner clarified that the v1 transcript and five-exchange context are disposable placeholders. This note defines a fresh engine; it does not implement one or authorize touching the live database. [CONTEXT.md](../../../../CONTEXT.md) and [MEMORY.md](../../../../MEMORY.md) remain the product contracts.

## Current source, for removal planning

1. At daemon startup, `start_memory` opens the private v1 SQLite file only when persistence is enabled, then copies the five newest saved pairs into `AgentContext`. Disabled startup has no database and starts with empty in-memory history (`src/agent.rs`, `src/config.rs`, `src/memory.rs`).
2. The Unix socket checks peer UID and caps JSON request frames at 4096 bytes. Text reaches `Ask` or `AskWithSelection`; a finalized voice transcript reaches `AskStream` with a turn ID. Capture, raw audio and playback are outside conversation history (`src/ipc.rs`, `src/desktop/mod.rs`).
3. Ask and memory delete hold `TURN_LOCK` for ordering. Ask validates user-selected files, copies a bounded prompt from `AgentContext` and releases its history mutex before provider I/O, tools and approval waits. The latest request stays complete or fails the budget check. Tool-enabled prompts omit earlier tool-backed pairs (`src/inference/mod.rs`, `src/context/agent_context.rs`).
4. The model/tool loop holds call/result messages only for this turn. Rust enforces grants, limits and action approvals. A denied or failed action can yield an informational answer marked nonpersistable; a hard failure yields an error. Stream deltas precede the verified final answer (`src/inference/mod.rs`, `src/ipc.rs`).
5. A streamed turn takes the turn-state mutex for its final cancellation check and commit. Observed cancellation before commit prevents both save and history append. Otherwise an eligible answer saves to v1 SQLite first, when enabled, and then appends to `AgentContext`; an informational answer appends only there. The reply or final stream chunks follow. Failed delivery cannot undo a completed save or side effect. Nonstream Ask has no exact-turn cancellation lease (`src/inference/mod.rs`, `src/ipc.rs`).
6. `MemoryList` opens the existing file independently, even when persistence is disabled. `MemoryDelete` needs a same-socket approval, then deletes one saved row and reads survivors in a transaction. Enabled mode replaces `AgentContext` with the five newest survivors, dropping informational turns; disabled mode leaves normal in-memory history alone (`src/ipc.rs`, `src/inference/mod.rs`, `src/memory.rs`).

`MemoryStore` and `AgentContext` are two mutable context authorities today. `TURN_LOCK` spans provider and approval waits; the SQLite and history mutexes are brief. These observations describe code to replace, not behavior the new engine must emulate. Historical MVP 3 receipts remain true for that source revision.

Source anchors for the learner: `src/memory.rs` — Ctrl+F `pub(crate) fn save_exchange`; `src/context/agent_context.rs` — Ctrl+F `pub(crate) struct AgentContext`; `src/config.rs` — Ctrl+F `pub(crate) fn start_memory`; `src/inference/mod.rs` — Ctrl+F `if persistable && config.memory_enabled`; `src/ipc.rs` — Ctrl+F `Ok(Request::Ask { prompt })`; `src/desktop/mod.rs` — Ctrl+F `Request::AskStream {`.

## Fresh-store decision

Create a new versioned SQLite document-relational schema at the locked `~/.config/dope-agent/memory.db` only after the owner explicitly enables persistence. With persistence off, use the **same schema and engine API** on SQLite `:memory:`; create no disk database and hydrate no old data. The v1 `exchanges` table is not imported, transformed or read as context. There is no v1-to-document field map because the owner released those records and IDs from the new product contract.

| V1 field | New-engine treatment |
| --- | --- |
| `id`, `created_at` | Historical only. New documents get their own stable monotonic IDs and UTC timestamps; no legacy cursor or timestamp parity is promised. |
| `user_message`, `final_answer` | Historical only. New completed turns record validated text under the new document payload and provenance policy. |
| `tool_backed` | Historical marker is discarded with v1 data. New turns retain a tool-use classification so later tool-enabled prompts exclude stale tool-backed answers. |

The initial new document kind is `exchange`, with relational ID, kind, created/updated time, scope, source, revision and lifecycle metadata plus a bounded versioned payload for the original request and verified final answer. New IDs are monotonic and never reused after deletion; ties in UTC timestamps sort by ID. `source=user_turn` records the user's input and assistant response as a pair; it does not turn assistant claims into observed facts. Later observations, knowledge, episodes and tasks enter this same authority under their own validated kinds. Primary documents are authoritative. FTS and working-context projections are rebuildable; prompt snapshots, raw tool protocol and media buffers are transient. No extra transcript, activity or vector database is introduced.

Use a **different SQLite `user_version` and schema fingerprint** from v1. Detect an existing file read-only before any schema write. A new engine must refuse v1 or unknown files with a clear legacy/unsupported-store error; it must not overwrite, truncate, migrate or silently fall back to `:memory:`. A later, separately authorized operator action can archive or retire an old file and create the fresh database. The live file is not accessed in Stack 1 fixtures. Existing user data is disposable for the new design, but no real file operation is authorized by this documentation boundary.

## Turn lifetime in one engine

The engine owns all normal records and their prompt eligibility. An engine-owned, rebuildable working projection references eligible document IDs; it is never an independently writable conversation buffer. Prompt selection may change substantially from the five-pair placeholder; Stack 1 starts with a bounded recent window, while Stack 2 adds relevance, topics and retrieval.

| Turn | Engine action | Later normal context |
| --- | --- | --- |
| Eligible completed text or finalized voice turn | Validate and atomically insert an `exchange` with source and tool-use classification. Bound payload and retained records; choose and test the initial limits in S1-P2. | Available under the same snapshot policy in both modes; survives restart only when persistence is enabled. |
| Completed informational denial or failed-action report | Return the factual outcome to the client but insert no exchange. Keep raw call/result messages transient. | Absent from later context and restart. Unlike v1, the assistant will not recall that informational turn unless the user restates it. This avoids a second session transcript. |
| Cancelled turn or failure without a completed answer | Do not insert an exchange. Report known executed action outcomes without retrying them. | Absent. |
| Normal turn with persistence disabled | Use the same validated engine on `:memory:`. | Available only until daemon exit; no disk creation or old-file hydration. |
| Explicit private turn | Use a fresh disposable `:memory:` engine for this turn; inherit no normal history, retrieval, approvals or jobs. Explicit per-turn user grants still require the usual Rust checks. | Discard on settlement; absent from normal records, indexes, jobs and payload logs. |

The complete latest request, tool schema/result budgets, permission checks, one-use side-effect approvals, request ordering, exact streamed-turn cancellation and text/voice sharing remain product behavior. A deletion or correction invalidates dependent snapshots and projections before another Ask. New inspect/forget controls operate on new document IDs; v1 list/delete identity is not a cutover gate. No raw audio, screenshot, tool call, selected path or approval token becomes a memory document by default.

## Ownership and API boundary

`ContextEngine` owns the SQLite connection and all normal-context writes. Its narrow operations are: open and validate a new store; read an owned bounded snapshot; atomically commit an eligible completed turn with its lifecycle and provenance; list/inspect; correct or forget a new document ID; and create an isolated private instance. The daemon owns the engine. Snapshot assembly copies eligible records, releases the engine lock, then builds an immutable provider request using the existing budget rules. No database mutex or transaction spans model inference, capture, audio, tool execution or approval waits. `AgentContext` can temporarily supply pure formatting code, but its mutable history is removed by S1-P3.

Keep the turn lock through outcome settlement and normal-context commit. For streamed turns, cancellation is checked immediately before commit. A committed answer may outlive failed IPC delivery; a client must not replay an uncertain side-effect request automatically. A completed action cannot be undone by cancellation. Those limits need explicit UI/error reporting, not a second state store.

## Failure and recovery

New-store creation checks owner, canonical private parent, regular file and modes (`0700` directory, `0600` database and sidecars), SQLite integrity, exact version and schema, and required bundled SQLite capabilities. Reject an old, corrupt, unknown or unsafe database with an explicit error. Creation and each completed-turn commit are transactional; a failed transaction leaves the prior new-store state intact. Keep the rollback journal unless later measurement justifies a change. No error path resets a store or substitutes a different authority.

Before an owner-authorized live replacement, stop the daemon and make a verified private copy of the existing file, with `0600` mode under an owner-only directory and a recorded restore path. Archive/retire the old file only by an explicit operator action; never do so at startup or on list/delete. That copy can retain forgotten data, so its lifetime and removal are the owner's decision. S1-P2 uses only isolated temporary profiles and synthetic **new-schema** fixtures. It does not inspect or alter `~/.config/dope-agent/memory.db`.

**Source/doc distinction:** `docs/MEMORY.md` keeps v1 behavior as historical evidence. The new design does not promise v1 preservation, the old five-pair limit, or legacy list/delete compatibility. The current source has no fresh document engine or private Ask yet.

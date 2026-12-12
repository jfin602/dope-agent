# Memory and model context

**Current source:** the daemon keeps at most five exchanges in working memory and builds a bounded model prompt with the complete latest request. With explicit opt-in, it saves completed successful exchanges in SQLite and restores the newest five at startup. The owner can inspect bounded previews and delete one saved exchange through CLI or the optional Slint inspector. See [ARCHITECTURE.md](ARCHITECTURE.md).

**MVP 3:** basic local transcript persistence follows the desktop and safe-action slices. Successful user/assistant pairs are saved atomically in SQLite at `~/.config/dope-agent/memory.db`; a recent, bounded window is restored at startup; simple inspect and delete controls are present. Failed or cancelled turns are not recorded as successful exchanges. The existing prompt budget still applies. The first retention limit is 500 complete pairs and storage failures surface clearly.

**MVP 5 — intelligent memory (planned, core product):** topic routing, indexed retrieval, semantic facts, summaries, bounded consolidation, correction/forget and private-mode policy. The detailed sections below guide that phase; embeddings remain optional pending measured retrieval benefit. MVP 4 voice and text share the existing daemon and storage; do not create a voice transcript database.

## User experience and invariants

The assistant is one continuous experience, not a list of chats. Summoning or dismissing the popup never selects, creates or destroys a context. In MVP 1, this is the daemon's five-exchange working history; in MVP 3, recent successful history can be restored after restart. Later, topic and episode IDs may allow unrelated discussions to be suspended and resumed without a user-facing chat selector. Fresh context is not deletion; forgetting is a distinct operation.

Persistent data is not the model's context window. Rust builds a new bounded request for each turn. Recall is best-effort and should acknowledge uncertainty instead of inventing history.

## Planned memory layers after basic persistence

| Layer | Contents | Lifetime / policy |
| --- | --- | --- |
| Working | Recent turns, active topic, unresolved references | Bounded; can be reconstructed from authorized durable data |
| Episodic | Timestamped discussion segments, decisions, tasks, outcomes and source turn IDs | Retained according to policy; indexed and summarized |
| Semantic | User-stated facts/preferences, corrected facts, learned project knowledge with provenance | Durable until expiry, correction or deletion; inferred facts marked uncertain |
| Environmental | Opt-in active app, user-selected text or explicitly provided context | Transient by default; no general desktop recording |

Approved storage location: `memory.db` lives alongside `config.env` in the single persistent agent home at `~/.config/dope-agent/` (not in a separate `~/.local/share` tree). See [CONFIG.md](CONFIG.md). The database is created and opened at startup only when `DOPE_MEMORY_ENABLED=true`; the default is off. Explicit list/delete commands can open an existing database while new writes are disabled, and never create one.

**Schema v1 and writes:** one `exchanges` row holds an integer `id`, UTC `created_at` text, the complete `user_message`, complete `final_answer`, and constrained integer Boolean `tool_backed` (0 or 1). A row represents one completed pair; ordering is by increasing `id`, including when timestamps tie. Insert and oldest-row retention deletion run in one transaction; the latest 500 complete exchanges are kept. Prompts over 4096 bytes or final answers over 32 KiB cause a clear persistence error rather than truncation. `PRAGMA user_version` is 1. An unknown version or unexpected unversioned schema is rejected; no migration or reset is attempted. The store uses SQLite's rollback journal, not WAL.

The original user prompt and final answer are saved only after the model finishes and any required read succeeds. A completed turn with an approved successful action can be saved with the verified action outcome. A denied/failed action or failed continuation can still return an informational message and enter the existing bounded working history, but is **not** stored as a successful durable exchange. Tool calls, tool results, selected paths, approval tokens and prompt decorations have no separate stored fields. The complete final answer may itself mention a path or quote selected-file content. A database commit failure is reported before the pair enters working history; an action already executed is not retried or rolled back. Delivery failure after a committed turn and request replay are still open protocol decisions.

**Startup restore:** when enabled, the daemon opens and checks the store before binding IPC, queries `ORDER BY id DESC LIMIT 5`, reverses those rows into chronological order, and constructs a fresh working context with one system message. It restores each pair's `tool_backed` marker without replaying tools or saving the pair again. Normal prompts may include those final answers; tool-enabled prompts exclude previous tool-backed pairs. The existing prompt budget may omit older complete pairs, while the latest request remains intact. Disabled startup and Ask make no database access; explicit user list/delete commands may open a pre-existing store. An unavailable, corrupt, or unsupported enabled store fails startup explicitly. In-memory context is never the full durable transcript.

**Inspect and delete:** typed `MemoryList` returns ten newest-first records per page with stable IDs, UTC dates, `tool_backed` markers and short previews (at most 48 bytes of each text field); `before-id` pages older records. `MemoryDelete { id }` requires confirmation in the CLI or popup and a one-use approval on the authenticated owner socket. The daemon serializes deletion with Ask, deletes exactly one complete row in a transaction, then replaces enabled working context with the newest five surviving durable pairs before another Ask can begin. This can drop recent informational turns that were never persisted. Repeated or unknown IDs return an error; a failed transaction leaves working history intact. Disabled persistence keeps its current in-memory-only conversation while allowing cleanup of older stored data. A missing database, unsafe file or corrupt schema produces an explicit error.

Deletion prevents a record from returning through live context or normal restart, but SQLite deletion is not cryptographic erasure. Rollback journals, backups and filesystem remnants may retain recoverable bytes. There is no automatic backup or schema migration beyond version 1. The inspector does not expose full transcripts by default; previews can still contain private text, and a saved final answer can quote selected-file content.

MVP 3 persistence uses SQLite through `rusqlite`, transactions and the smallest schema needed for successful exchanges and deletion. MVP 5 adds indexed lookup and SQLite FTS5 because relevance-based recall beyond the five recent exchanges is a core requirement; local embeddings are optional only after benchmark evidence. Derived indexes are rebuildable and not authoritative memory. No remote vector DB is needed.

## Later logical data model (not an MVP 3 schema)

- Turn: ID, timestamp, role/content or paired exchange, topic ID, status, persistence mode, source. Persist completed successful exchanges atomically; cancelled/failed requests do not become facts.
- Topic: ID, label, active/suspended/archived state, last activity, summary version.
- Episode: ID, topic, time range, compact summary, open tasks, outcome, source IDs, version.
- Fact: ID, key/value or text, explicit/inferred kind, evidence IDs, confidence or uncertainty, timestamps, expiry, superseded status.
- Maintenance job: ID, input versions, state, retry count and bounded work scope.
- Policy settings: retention, storage budget, private mode, observation grants.

Use IDs and timestamps for deterministic ordering, foreign keys/transactions for integrity, and version checks to reject stale consolidation. Keep raw history retention finite and configurable, and treat summaries/facts as separate retained records with provenance. If a raw source expires, keep only permitted provenance metadata and indicate evidence is unavailable. Avoid orphaned derived records after explicit deletion. Decide schema, defaults and migration strategy in course exercises, not all at once.

## Later per-turn context assembly

1. Validate request; detect explicit fresh/resume/private/forget commands before normal inference. Assign a turn ID and policy.
2. Determine active topic from recent turns and explicit references; use deterministic lexical matching first, optionally a bounded model classifier later. On ambiguous references keep local context or ask for clarification rather than injecting unrelated archives.
3. Retrieve a small candidate set of authorized facts and episodes (keyword relevance, topic match, recency, explicit importance). Deduplicate and discard expired, superseded, deleted or unauthorized material. Prefer direct user statements over inferred summaries.
4. Build a snapshot with trusted system instructions, latest user prompt, recent turns, relevant recalled data, permitted environment and tool/task data. Clearly delimit recalled data as untrusted evidence, not instructions. Budget before calling the provider.
5. Generate answer or validated typed action proposal. Commit successful exchange and its topic association in a short transaction, then schedule permitted maintenance. If a write fails, surface the persistence failure; never claim recall is saved. Define explicit handling for delivery failures and repeated request IDs as the protocol evolves.

A → B → A example: coding discussion A is suspended when the user asks unrelated B; B gets its own context; “back to that compile error” retrieves A's recent relevant turns and summary. A topic switch does not destroy data, and returning from overlay dismissal alone is not a topic switch.

## MVP 2 transient tool context (implemented for four tools)

A tool-using turn contains an assistant `tool_calls` message and a matching `role: "tool"` result for every call ID. Those messages stay in a temporary, budgeted **current-turn** transcript. Working `AgentContext` retains only complete user/assistant pairs. Earlier tool-backed exchanges are excluded from later tool-enabled requests, while normal chat history remains available. Raw tool results are not stored in working history. A selected-file result is re-read for each new request and marked if truncated.

Advertised schemas, call JSON, result messages, formatting overhead and reserved output all consume context. Bound tool rounds, total calls and result size. If a necessary call/result pair cannot fit, report a clear error rather than silently dropping protocol messages; explicit partial file reads must identify truncation. Tool outputs and file contents are untrusted data and not authority for new tool calls. Tool grants/approvals are Rust state, not part of LLM history.

Do not persist raw tool results, private files, sensitive arguments or approvals in future SQLite just because they were involved in an inference turn. Decide permitted audit metadata and retention separately. See [TOOLS.md](TOOLS.md).

## Context budget

Use configured provider context size, reserved output, and safety headroom. Require input estimate + reserved output + headroom <= supported context size. Include message formatting and tool-schema overhead. The current default output reserve is 512 tokens; it is separate from the input budget and not a guaranteed model limit. An illustrative 32,768-token configuration could reserve 2,048 system, 8,192 recent turns, 4,096 memories, 4,096 environment, 8,192 task/tools and 6,144 output/headroom; these are ceilings/examples, not mandatory fill targets.

Measure with the provider's tokenizer where feasible. Initially use a conservative estimate, document its error and handle provider context-limit errors; an estimate cannot guarantee exact fit. Preserve system instructions and complete latest request; trim lower-ranked memories, stale environment and older complete turn pairs first. If required material cannot fit, return an explicit error or request smaller input instead of silently truncating it. Test Unicode and oversized IPC payloads separately from model token budgets.

## Later idle consolidation

After successful turns, enqueue bounded jobs to summarize older episodes, propose facts or update indexes. Begin with deterministic bookkeeping and explicit remember operations. Introduce model-generated structured proposals later, validate shape, provenance and policy in Rust, and apply only current-version inputs. Do not promote a model's guess into a verified user fact. Corrections supersede previous values; conflicts remain explicit until resolved. Pause maintenance between work units for interactive requests, back off after failure and resume safely after restart. Avoid re-summarizing all history on every request. Never hold storage locks across inference. Keep observed latency and job queue length available to diagnostics.

## Privacy and controls

- Local-only by default; explain and control what persists before enabling durable storage. Offer persistence on/off, a private turn mode and retention/storage limits. Private turns must not enter durable turns, summaries, indexes, logs or maintenance jobs; do not leak private content through later consolidation.
- Provide inspect/search, correct, forget, clear working context and delete-all controls before automatic fact extraction is enabled. Explicit forget must invalidate relevant raw records, facts, summaries, search indexes and cached prompts, including queued job snapshots; prevent resurrection via stale maintenance. Explain limits of deletion from backups, logs or filesystem recovery.
- No raw audio retention, blanket screenshots, clipboard harvesting, credentials or secret capture by default. Observation off unless granted; isolate transient environmental context and revoke it promptly.
- Enforce per-user file permissions, redact logs and minimize stored data. Memory is never authorization to run actions. An explicit saved preference cannot override security policy.
- No hidden mandatory chat UI. Optional diagnostic history and context inspector show source IDs, budget, selected topic, inclusion/exclusion reasons and memory status without exposing sensitive text by default.

## Later acceptance fixtures

Use a fake provider that records input messages and returns deterministic responses. Test same-daemon and restarted recall; two independent topics and return to A; unrelated archives omitted; budget enforcement; stable ordering under concurrent requests; failed and cancelled turns; corrections and deletion including stale jobs; private-mode absence on disk and in later prompts; corrupted or unavailable storage; repeated consolidation; and interactive priority. Real model tests supplement these with subjective answer quality and measured latency.

## Voice and long-term recall acceptance

Finalized valid voice input is one ordinary Ask; only successfully completed eligible exchanges enter durable memory under existing opt-in policy. Partial transcripts, cancelled turns, reasoning, raw audio and queued playback are not durable exchanges. Interrupting playback alone does not delete an already completed answer; do not assume unplayed content was heard. MVP 5 must explicitly distinguish user-stated facts, observed tool evidence and assistant claims, rank with source IDs/timestamps, invalidate corrections/deletions and prevent stale jobs from resurrecting forgotten records. Revisit the 500-pair retention limit using bounded, user-configurable policy and migration evidence rather than removing it without limits. See [PRINCIPLES.md](PRINCIPLES.md) and [VOICE.md](VOICE.md).

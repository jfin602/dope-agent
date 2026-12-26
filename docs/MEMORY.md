# Memory and model context

**Current source:** the daemon keeps at most five exchanges in working memory and builds a bounded model prompt with the complete latest request. With explicit opt-in, it saves completed successful exchanges in SQLite and restores the newest five at startup. The owner can inspect bounded previews and delete one saved exchange through CLI or the optional Slint inspector. See [ARCHITECTURE.md](ARCHITECTURE.md).

**MVP 3:** basic local transcript persistence follows the desktop and safe-action slices. Successful user/assistant pairs are saved atomically in SQLite at `~/.config/dope-agent/memory.db`; a recent, bounded window is restored at startup; simple inspect and delete controls are present. Failed or cancelled turns are not recorded as successful exchanges. The existing prompt budget still applies. The first retention limit is 500 complete pairs and storage failures surface clearly.

**MVP 5 — unified context engine (owner-approved 2026-12-26, not implemented):** one authoritative SQLite hybrid document-relational system for every memory and context category, including permissioned desktop observations. The owner later designated v1 transcript data and the five-exchange buffer as disposable placeholders. Build a fresh schema and retire the independent conversation buffer; reject an existing legacy file without changing it until a separate operator action. The [context contract](CONTEXT.md) defines ingestion, retrieval, prompt assembly, scheduling and screen grounding; this document governs storage and memory lifecycle. MVP 4 voice and text continue to share the existing daemon. Embeddings remain optional pending measured benefit; no separate memory database.

## User experience and invariants

The assistant is one continuous experience, not a list of chats. Summoning or dismissing the popup never selects, creates or destroys a context. In MVP 1, this is the daemon's five-exchange working history; in MVP 3, recent successful history can be restored after restart. Later, topic and episode IDs may allow unrelated discussions to be suspended and resumed without a user-facing chat selector. Fresh context is not deletion; forgetting is a distinct operation.

Persistent data is not the model's context window. Rust builds a new bounded request for each turn. Recall is best-effort and should acknowledge uncertainty instead of inventing history.

## Logical memory layers (same engine/schema per brain, not parallel stores)

| Layer | Contents | Lifetime / policy |
| --- | --- | --- |
| Working | Recent turns, active topic, unresolved references | Bounded; can be reconstructed from authorized durable data |
| Episodic | Timestamped discussion segments, decisions, tasks, outcomes and source turn IDs | Retained according to policy; indexed and summarized |
| Semantic | User-stated facts/preferences, corrected facts, learned project knowledge with provenance | Durable until expiry, correction or deletion; inferred facts marked uncertain |
| Environmental | Opt-in active app and event-driven screen interpretations, user-selected evidence | Raw images transient; permitted minimized observations may persist only with explicit storage permission |

### Current v1 storage and behavior (historical baseline until replaced)

The following describes implemented v1, not the future authority model. Preserve its acceptance history and protections.

Approved storage location: `memory.db` lives alongside `config.env` in the single persistent agent home at `~/.config/dope-agent/` (not in a separate `~/.local/share` tree). See [CONFIG.md](CONFIG.md). The database is created and opened at startup only when `DOPE_MEMORY_ENABLED=true`; the default is off. Explicit list/delete commands can open an existing database while new writes are disabled, and never create one.

**Schema v1 and writes:** one `exchanges` row holds an integer `id`, UTC `created_at` text, the complete `user_message`, complete `final_answer`, and constrained integer Boolean `tool_backed` (0 or 1). A row represents one completed pair; ordering is by increasing `id`, including when timestamps tie. Insert and oldest-row retention deletion run in one transaction; the latest 500 complete exchanges are kept. Prompts over 4096 bytes or final answers over 32 KiB cause a clear persistence error rather than truncation. `PRAGMA user_version` is 1. An unknown version or unexpected unversioned schema is rejected; no migration or reset is attempted. The store uses SQLite's rollback journal, not WAL.

The original user prompt and final answer are saved only after the model finishes and any required read succeeds. A completed turn with an approved successful action can be saved with the verified action outcome. A denied/failed action or failed continuation can still return an informational message and enter the existing bounded working history, but is **not** stored as a successful durable exchange. Tool calls, tool results, selected paths, approval tokens and prompt decorations have no separate stored fields. The complete final answer may itself mention a path or quote selected-file content. A database commit failure is reported before the pair enters working history; an action already executed is not retried or rolled back. Delivery failure after a committed turn and request replay are still open protocol decisions.

**Startup restore:** when enabled, the daemon opens and checks the store before binding IPC, queries `ORDER BY id DESC LIMIT 5`, reverses those rows into chronological order, and constructs a fresh working context with one system message. It restores each pair's `tool_backed` marker without replaying tools or saving the pair again. Normal prompts may include those final answers; tool-enabled prompts exclude previous tool-backed pairs. The existing prompt budget may omit older complete pairs, while the latest request remains intact. Disabled startup and Ask make no database access; explicit user list/delete commands may open a pre-existing store. An unavailable, corrupt, or unsupported enabled store fails startup explicitly. In-memory context is never the full durable transcript.

**Inspect and delete:** typed `MemoryList` returns ten newest-first records per page with stable IDs, UTC dates, `tool_backed` markers and short previews (at most 48 bytes of each text field); `before-id` pages older records. `MemoryDelete { id }` requires confirmation in the CLI or popup and a one-use approval on the authenticated owner socket. The daemon serializes deletion with Ask, deletes exactly one complete row in a transaction, then replaces enabled working context with the newest five surviving durable pairs before another Ask can begin. This can drop recent informational turns that were never persisted. Repeated or unknown IDs return an error; a failed transaction leaves working history intact. Disabled persistence keeps its current in-memory-only conversation while allowing cleanup of older stored data. A missing database, unsafe file or corrupt schema produces an explicit error.

Deletion prevents a record from returning through live context or normal restart, but SQLite deletion is not cryptographic erasure. Rollback journals, backups and filesystem remnants may retain recoverable bytes. There is no automatic backup or schema migration beyond version 1. The inspector does not expose full transcripts by default; previews can still contain private text, and a saved final answer can quote selected-file content.

MVP 3 persistence uses SQLite through `rusqlite`, transactions and the smallest schema needed for successful exchanges and deletion. MVP 5 replaces this dual authority with a fresh unified document engine and adds indexed lookup and SQLite FTS5 because relevance-based recall is a core requirement. V1 data and its retention rule are not imported as product requirements; the source's historical checks and receipts still describe v1. Local embeddings are optional only after benchmark evidence. Derived indexes are rebuildable and not authoritative memory. No remote vector DB is needed.

## Selected project-brain isolation contract (2026-12-27; not implemented)

Per [PROJECTS.md](PROJECTS.md), the general brain retains `~/.config/dope-agent/memory.db` (or `:memory:` when general persistence disabled); creating a named project deliberately allocates `~/.config/dope-agent/projects/<stable-id>/memory.db` with the **same schema and lifecycle**. Each project has its own durable exchanges, FTS, lessons, episodes, summaries, sources, revisions and retention. No project record is automatically copied to global, another project, or a common transcript. The same configured model, speech and daemon serve every brain; selected brain ID is part of trusted Rust state, not a model tool argument. Memory inspect/delete/correct/forget commands must identify the active brain in the UI and bind both brain ID and record ID.

The existing global five-exchange `AgentContext` is **not isolation-safe** if reused while switching databases. Replace it with correctly partitioned state before enabling selection; no shared mutable history across brain boundaries. Bind queued events, tool approvals, voice streams and maintenance to brain ID + epoch to reject late contamination. Project registration metadata files are not an alternate memory store. Creation of a project is a visible persistence opt-in regardless of the general `DOPE_MEMORY_ENABLED` flag; private turns are still temporary and project raw source is not automatically persisted. Separate files reduce accidental cross-contamination but do not provide encryption, cryptographic erasure or corruption-proof storage.

## Selected MVP 5 document model (not implemented)

Use bundled SQLite through existing rusqlite. One primary document collection is the initial design, with typed Rust payloads serialized as JSON (SQLite JSONB only if measured or needed and verified against the bundled version). Keep required metadata relational and indexed; use additional relational tables for evidence edges, revisions, and bounded maintenance as needed. FTS5 is a rebuildable derived index, not authoritative data. No external database or mandatory embeddings.

| Field | Contract |
| --- | --- |
| id | Stable identity within the new store; no legacy ID mapping |
| kind | Exchange, observation, working context, knowledge, episode, task; validated enum |
| created_at / updated_at | UTC timestamps with stable deterministic ordering |
| scope_id | Optional project/topic/activity association |
| source | User, desktop, tool or assistant; distinguish evidence from inference |
| summary / payload | Bounded searchable text plus validated versioned JSON |
| importance / expires_at | Bounded ranking signal and retention policy |
| version | Optimistic revision check, including schema/payload version as needed |

Completed eligible new exchanges remain atomic and retain their original request, verified final answer and tool-use classification. A working-context document is a revisioned projection of evidence, not a competing transcript; stale or deleted evidence invalidates it. Knowledge records distinguish explicit user statements, direct observations, verified tool outcomes, assistant claims and uncertain inference. Tasks reflect explicit user objectives or clearly marked inferred open issues, never autonomous action authority. Episodes summarize time ranges and retain source references.

### Fresh-store creation and lifetime

Create a different versioned schema with explicit validation and transaction rollback. Reject v1, unknown, unversioned nonempty, corrupt and unsafe files without modifying them; do not reset, truncate or silently substitute a new store. A real legacy file requires a separately authorized operator retirement action and verified private backup before the locked path can host the fresh store. Retain restrictive ownership and file modes; start with rollback journal, not WAL, until measured concurrency needs and sidecar/privacy safety are demonstrated. Rebuild FTS transactionally or fail closed. Verify new-store restart and inspect/forget behavior; never touch the user's live database during fixtures. Backups can retain deleted data and need an explicit owner-managed lifetime.

Use the same engine and schema in the general brain on disk when explicitly enabled, or SQLite :memory: when general persistence is disabled; never hydrate old general durable data in disabled mode. Independently opted-in project brains use their own private on-disk store when selected. Private turns use isolated transient context and must not contribute to later normal turns, jobs, durable logs or indexes. No separate voice, transcript, desktop, knowledge or vector database **within any brain**; project-brain databases are intentional independent instances of the same engine. Runtime buffers and read-only snapshots are bounded and do not own memory.

### Retention and provenance

Enforce initial bounded payload and exchange limits in Stack 1, then per-kind time/count/byte ceilings and a global storage budget before enabling automatic observation. The v1 500-exchange bound is not a new-store requirement. Index only policy-eligible text; exclude expired, superseded, forgotten or unauthorized documents. Derived summaries retain evidence edges; expiry may preserve permitted provenance metadata with unavailable-evidence status, whereas explicit forget invalidates dependent documents and search/prompt caches, queued work and in-flight commits. Deletion is not cryptographic erasure. Rust controls transactions, permissions and version checks; model proposals cannot authorize writes.

### Context assembly

Follow [CONTEXT.md](CONTEXT.md): retrieve deterministically by scope, recency, lexical relevance and provenance; build a fresh bounded snapshot with the entire latest request, trusted system instructions, relevant recent exchanges, working context and eligible evidence. Do not inject unrelated archives or stale screen observations. Keep optional images, formatting, tools and output reserves in the same budget. Voice and text use the same path; no memory locks across model calls.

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
- No raw audio retention, blanket screenshots, clipboard harvesting, credentials or secret capture by default. Observation off unless granted; permissioned event-driven capture uses bounded RAM and separately authorized minimized interpretations. Revoke promptly and invalidate pending capture, jobs and prompt context.
- Enforce per-user file permissions, redact logs and minimize stored data. Memory is never authorization to run actions. An explicit saved preference cannot override security policy.
- No hidden mandatory chat UI. Optional diagnostic history and context inspector show source IDs, budget, selected topic, inclusion/exclusion reasons and memory status without exposing sensitive text by default.

## Later acceptance fixtures

Use a fake provider that records input messages and returns deterministic responses. Test same-daemon and restarted recall; two independent topics and return to A; unrelated archives omitted; budget enforcement; stable ordering under concurrent requests; failed and cancelled turns; corrections and deletion including stale jobs; private-mode absence on disk and in later prompts; corrupted or unavailable storage; repeated consolidation; and interactive priority. Real model tests supplement these with subjective answer quality and measured latency.

## Voice and long-term recall acceptance

Finalized valid voice input is one ordinary Ask; only successfully completed eligible exchanges enter durable memory under existing opt-in policy. Partial transcripts, cancelled turns, reasoning, raw audio and queued playback are not durable exchanges. Interrupting playback alone does not delete an already completed answer; do not assume unplayed content was heard. MVP 5 must explicitly distinguish user-stated facts, observed tool evidence and assistant claims, rank with source IDs/timestamps, invalidate corrections/deletions and prevent stale jobs from resurrecting forgotten records. Define and test new bounded retention limits without treating the v1 500-pair rule as a requirement. See [PRINCIPLES.md](PRINCIPLES.md) and [VOICE.md](VOICE.md).

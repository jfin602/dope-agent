# Codex Prompt 04 — Memory inspection, deletion and MVP 3 qualification

**Depends on Prompts 01–03.** Read `AGENTS.md`, `docs/COURSE.md`, `docs/MEMORY.md`, `docs/CONFIG.md`, `docs/TOOLS.md`, the three earlier task reports and the latest source. **Finish MVP 3, then stop; do not start MVP 4.**

## Goal

Allow the current Unix user to inspect and delete successful stored exchanges from CLI and the Slint popup. Deletion must immediately affect live context and stay deleted after restart. Qualify MVP 3, reconcile documentation and set the next course checkpoint.

## Source anchors

- `src/protocol.rs` — Ctrl+F `pub enum Request` / `pub enum Response` (typed IPC).
- `src/ipc.rs` — Ctrl+F `fn handle_client(` / `MAX_FRAME_BYTES` (same-user authenticated socket, 4096-byte frames).
- `src/main.rs` — Ctrl+F `match command.as_deref()`; `src/commands.rs` — Ctrl+F `pub fn help()`.
- `src/desktop/mod.rs` — Ctrl+F `pub(crate) fn run()`; `ui/assistant.slint` — Ctrl+F `export component AssistantWindow`.
- `src/context/agent_context.rs` — Ctrl+F `tool_exchanges`; `src/memory.rs` — schema and store APIs.

## Implement

1. Add **user-initiated typed IPC** operations for bounded `MemoryList` and `MemoryDelete { id }`, with small typed results/error handling. These are not LLM-facing tools; user prompt text cannot self-authorize memory deletion.
2. Expose a minimal CLI, e.g. `dope-agent memory list` and `dope-agent memory delete <id>`. Require explicit deletion confirmation, failing closed on EOF/non-interactive use. No accidental implicit yes, no raw transcript logging. An optional bounded `show <id>` is acceptable when it adds value.
3. Add a compact **optional** memory inspector to the existing Slint popup: show recent record ID/date/short previews, select an exchange, and require clear confirmation before deleting. Do not add traditional chat/session selection; keep the existing tool approvals, hotkey, Sticky/Pin and UI responsiveness intact.
4. Use deterministic stable IDs and bounded/paginated listings (e.g. 10–20 items) so the 4096-byte IPC response is never exceeded. Limit preview lengths. Ensure these commands are available to the authenticated owner for old records even if new persistence is currently disabled, without silently creating a fresh DB.
5. Delete transactionally with explicit missing-ID handling. **Remove deleted content from live `AgentContext` before another Ask**; prefer rebuilding bounded working history from remaining permitted DB records under existing turn-order coordination. Ensure deleted content cannot be reintroduced by queued turns, cached snapshots or restart. Preserve surviving `tool_backed` markers and adjacency.
6. If a delete fails or rolls back, don't falsely report success or clear surviving history. Explain limits: SQLite deletion isn't guaranteed secure wiping of WAL, backups or filesystem remnants. Do not claim cryptographic erasure or silently delete unrelated memory.
7. Update `README.md`, `docs/COURSE.md`, `docs/ROADMAP.md`, `docs/ARCHITECTURE.md`, `docs/MEMORY.md`, `docs/CONFIG.md` and `AGENTS.md` as appropriate. Document opt-in configuration, retention, schema, privacy restrictions, CLI/UI usage, memory-off/list/delete behavior and backup/migration limits.
8. Set next hands-on checkpoint to **MVP 4.1** only after evidence supports MVP 3's declared acceptance; otherwise record precise remaining MVP 3 checks. No topics, FTS, embeddings, voice, semantic memory, background collectors or MVP 4 source work.

## Tests and final acceptance

- List recent records in stable order, with IDs and bounded previews; malformed/oversized/unauthorized IPC requests fail safely.
- Delete a stored record; verify immediate absence from list and **current prompt context**, then stop/restart daemon and verify it remains absent.
- Repeated deletion or missing ID has an honest outcome. Surviving history remains correctly ordered and tool-backed flags stay correct.
- Opt-in off prevents new writes; inspect/delete previously stored content still work under documented ownership policy. Bad DB/modes/corruption produce explicit errors.
- A completed successful exchange survives a real restart; failed/denied/cancelled turns do not turn into false success. Existing four tools and approval-denial flow still function, and no transient tool content is auto-persisted.
- Mandatory: `cargo fmt --all`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings` and `cargo test --all-targets`.
- Where available, perform local-model and Mint/X11 GUI smoke tests. **Do not claim installed-desktop or live LM Studio acceptance based only on source/mock tests.**

## Final handoff and reporting

Commit implementation and docs logically (e.g. `feat(memory): add inspect and delete controls` plus `docs: qualify MVP 3`). **Do not push without authorization.** Report schema/version, enabled/disabled policy, exact stored/excluded content, retention, controls, test commands/results, actual restart/desktop/model acceptance, any open gaps and the next lesson.

**Definition of MVP 3 complete:** successful opted-in exchanges persist atomically, limited recent history survives restart under the existing context budget, and deleted exchanges cannot return during the same daemon session or after restart.

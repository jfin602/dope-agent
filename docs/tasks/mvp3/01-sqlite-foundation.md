# Codex Prompt 01 — SQLite schema and private database foundation

**Repository:** `jfin602/dope-agent`. **Execute this task only; do not begin Task 02.** First read `AGENTS.md`, `docs/ROADMAP.md`, `docs/COURSE.md`, `docs/MEMORY.md`, `docs/CONFIG.md`, `docs/TOOLS.md` and the current code. Preserve MVP 2 as implemented.

## Goal and scope

Introduce a small, versioned SQLite memory store with restrictive Linux permissions. Keep it disconnected from live inference: no automatic history writes, restore, memory commands or GUI controls in this stage.

## Source anchors

- `src/config.rs` — Ctrl+F `pub(crate) struct AgentPaths`; `AgentPaths` already reserves `root` and `memory`, but does not yet open the database.
- `src/agent.rs` — Ctrl+F `let paths = AgentPaths::new()`.
- `src/context/agent_context.rs` — Ctrl+F `pub(crate) fn append_exchange` and `tool_exchanges` to understand current pair semantics.
- `Cargo.toml` and `src/main.rs` — module registration and dependencies.

## Implement

1. Add `rusqlite` with only needed features (bundled SQLite is acceptable when needed for portable building). Add flat `src/memory.rs`, register it in `src/main.rs`; avoid a generic repository/ORM or async infrastructure.
2. Expose a narrow accessor on `AgentPaths` for the **locked** path `~/.config/dope-agent/memory.db` and required parent. Keep `config.env` independent, with no working-directory-dependent storage root.
3. Implement a testable `MemoryStore::open_at(&Path)`-style API and production helper using `AgentPaths`. Tests must pass their own isolated temporary path and never create/delete the real user's database.
4. Use a minimal durable exchange schema with stable integer ID, creation timestamp, complete user message, complete **final** assistant answer, and `tool_backed` Boolean/constraint. One row per complete exchange is acceptable and naturally atomic; alternatively use two linked message rows in one transaction. Choose, document, and retain a stable order; do not save intermediate tool messages.
5. Version the schema (e.g. `PRAGMA user_version = 1`), initialize idempotently, and fail clearly on unsupported new versions/corrupt DB. Never silently drop/reset old data or invent migrations beyond version 1.
6. Create the application directory only when persistence is actually enabled later. Validate existing path type, ownership and unsafe symlink cases. On Linux target home `0700` and DB `0600`; account for SQLite journal/sidecar permissions (avoid unnecessary WAL for MVP 3). Do not change permissions of unrelated parents. Avoid printing SQL parameters or conversation contents in logs.
7. Error paths must surface for invalid, missing-parent, corrupt, read-only, wrong-owner or unsafe database files, without silently switching to an in-memory database.

## Tests and acceptance

Verify an isolated new DB is created with schema/version; reopening preserves data; malformed path, unexpected file type/symlink, corrupt or unsupported schema fail safely; Linux ownership/modes are correct; none of the tests touch real `~/.config/dope-agent`. Include a small fixture row if necessary to prove reopen works, not a production write path.

Run `cargo fmt --all`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings` and `cargo test --all-targets`. Focus tests on meaningful boundaries rather than huge mocks.

## Stop / handoff

Commit narrowly (example `feat(memory): add private versioned SQLite store`) but **do not push unless authorized**. Report chosen schema, version, access API, permissions, observed test results and any open issue. Stop before adding inference persistence, recall or controls.

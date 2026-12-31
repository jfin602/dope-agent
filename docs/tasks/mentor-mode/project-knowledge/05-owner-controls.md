# 05 — Project knowledge visibility and owner controls

## Outcome and Rust concept

The selected Projects and Memory pages show available docs, source-derived facts, freshness and refresh state. The owner can inspect, correct and forget one fact, or refresh eligible docs, with authoritative project/epoch checks. This slice teaches typed state and stale-response fencing across the Slint client and daemon.

## Read set and ownership

Require accepted [04](04-knowledge-refresh.md). Read [PROJECTS.md](../../../PROJECTS.md), [MENTOR.md](../../../MENTOR.md), [MEMORY.md](../../../MEMORY.md), current `src/protocol.rs` (Ctrl+F `MemorySearchScoped`), `src/ipc.rs` (Ctrl+F `MemorySearchScoped`), `src/desktop/projects.rs` (Ctrl+F `apply_terminal_status`), `src/desktop/mod.rs` (Ctrl+F `memory_correct` or current callback), `ui/assistant.slint` (Ctrl+F `memory-detail` or current field) and CLI. Keep a single IPC/UI writer for shared files.

## Interface contract

- Show the confirmed project name/root, Terminal Diagnostics ready/unavailable/revoked status, docs found/skipped/truncated, refresh state and each fact's source path, age, freshness and attribution. General mode shows none of the selected project's docs or facts. Do not display a new project title or fact list until daemon confirmation.
- Show the active brain's current logical document (`PROJECT.md` for a selected project, `MEMORY.md` for General) with its brain, revision, freshness and last update time. Make clear that each is stored in its own existing SQLite brain and only presented as Markdown, with no separate files in the agent home or project source folder. A partial or unavailable rendering must be labeled; the owner can inspect its contributing facts and correct or forget them through the existing memory controls.
- Preserve existing selected-brain Memory search/inspect/correct/forget. Add the minimum typed operations needed for docs map, refresh and source-linked fact inspection. Require brain ID, epoch and expected revision for mutations. A stale UI callback or CLI request after switch/re-link/restart cannot change another brain.
- Make owner corrections visibly higher authority than model-derived claims and preserve their provenance. Forget one source-backed fact or its source lineage without silently deleting unrelated conversations. Refresh must not resurrect a forgotten fact from an unchanged source; define an explicit reset/relearn action if desired.
- Keep previews bounded by IPC frame limits. Do not expose raw doc text by default in Memory or logs. Show a clear error when sandbox/docs/model are unavailable; text Ask, voice fallback, project selection and memory inspection remain usable.

## Checks and boundary

Exercise native disposable Slint/CLI flows where available: long project title, docs absent/present/truncated, refresh, inspect, correction, forget, reselect, A/B switch, General return, daemon restart, stale callbacks and per-command diagnostic approval. Verify no source body or other project's facts appear in the wrong page. Keep UI source checks distinct from native desktop and installed results. Stop on cross-brain mutation or stale UI approval.

Commit an accepted boundary as `project knowledge 05: expose project facts and refresh controls`.

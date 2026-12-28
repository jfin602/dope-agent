# Mentor integration interface freeze — 2026-12-28

This note freezes names and ownership for the current bounded run. It is a design seam, not evidence that project selection or storage exists.

- `BrainId`: trusted `General | Project(stable_id)`; the daemon owns the active value. A selection response carries the confirmed stable ID, display name, canonical root and monotonic `ScopeEpoch`.
- Each admitted turn captures immutable `BrainId` and `ScopeEpoch`. Text, voice, tool proposals, approvals, memory operations and delayed work must compare that pair before use and commit. Existing integer memory IDs become `(BrainId, ScopeEpoch, record_id)` at the IPC boundary.
- Management IPC will use typed create/list/rename/re-link/unregister/restore/delete and select/general/status operations. A switch that has not verified turn, approval, speech and background settlement returns `Busy` or `Settling`; no client changes its title optimistically. Selection and the confirmed root-read grant form one daemon transition. Terminal permission remains distinct and ephemeral.
- MVP 5 owns the only context schema and v1 migration. Mentor 01 owns registry metadata and private DB creation only after that engine is accepted on the integration branch. Mentor 03 owns brain routing and shared IPC; 05 owns workspace reads; 02/04 own Slint presentation; 06/09 own teaching and learning records; 08 owns terminal integration. The sole integration owner serializes edits to `src/inference/mod.rs`, `src/protocol.rs`, `src/ipc.rs`, `src/desktop/mod.rs`, `ui/assistant.slint` and context schema.
- This run owns only Mentor 07's independent `src/tools/terminal_sandbox.rs`, narrow `src/tools/mod.rs` registration, fixtures, and its receipt. The runner is internal and has no selection, IPC, model tool or UI activation.

Main at `b521393` still has v1 `MemoryStore` plus mutable `AgentContext`. Its available MVP 5 worktrees are unmerged, and the off-main engine rejects legacy v1 while current product authority requires lossless v1 migration. Mentor 01–06 and 08–10 remain blocked pending separately authorized MVP 5 integration and acceptance.

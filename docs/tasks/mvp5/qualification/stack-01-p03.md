# S1-P3 qualification — one normal context authority

Status: source and isolated-fixture PASS. Baseline: S1-P2 commit `cafba27f55ca747bf6804a8d568f90c3126a18c3`. This receipt travels with the S1-P3 commit.

## Scope and setup

`AgentConfig` now owns one `ContextEngine` connection. Disabled mode starts with the fresh schema in SQLite `:memory:` and never opens a disk store; enabled startup replaces that empty instance with the validated new store. Normal Ask copies up to 16 engine-owned exchanges into an immutable prompt snapshot, releases the mutex before provider/tool/approval work, and commits only an eligible completed answer under the existing turn and cancellation locks. Informational denied/failed-action reports return to the client without entering future context. `MemoryStore` and the independent `AgentConfig.conversation` were removed. The old `AgentContext` formatter is instantiated only for each snapshot; its remaining mutable test helpers are cleanup for S1-P4.

All databases used in tests are `tempfile` fixtures or SQLite `:memory:`. Provider requests used loopback fake HTTP servers. No live database, model, microphone, screen, installation or service was accessed.

## Commands and results

- `cargo fmt && cargo test --no-run -q` — PASS after test updates.
- `cargo test -q` — PASS, 148 passed and 5 existing asset/device tests ignored.
- `make verify` — PASS: formatting, all-target check, Clippy with warnings denied, and all-target tests (148 passed, 5 ignored).
- `git diff --check` — PASS.

Focused fixtures cover persistent restart recall; disabled no-file and no-hydration; fake text then streamed Ask sharing history; completed/cancelled/provider-failed and denied outcomes; new-ID forget with failed-delete rollback and next-snapshot invalidation; tool-backed exclusion; oversized latest budget rejection; ordered turns; and a blocked provider/approval with the engine mutex available. Synthetic v1 startup rejection leaves its bytes unchanged. Existing IPC and tool safety tests also pass.

## Limits and next gate

No live model, desktop, installed package or real database acceptance is claimed. The test stream exercises the same `AskStream` inference path used after voice transcription but does not capture audio. The compatibility `MemoryList` and `MemoryDelete` names now address active new-store documents. S1-P4 must add explicit private Ask, verify cross-mode isolation and controls, and reconcile stale v1 documentation before Stack 1 release.

# 01 — Ready diagnostics at confirmed project selection

Date: 2026-12-30. Base: `fc061a31eac418885d095a276e8e8cd7a8d1f4c0`. Head: the `project knowledge 01` commit containing this receipt. Worktree: `codex/project-knowledge-run`. The owner checkout remained unchanged; its prepared docs were copied into this worktree before editing.

## Source behavior

Confirmed project selection validates the registered root and existing brain, then preflights the same pinned root used by the offline/read-only terminal runner. It publishes the project read grant and a fresh terminal grant in one brain epoch when preflight succeeds. A preflight failure still selects the project for bounded file reads, but records an unavailable reason and advertises no diagnostic tool. Revoke, General, switch and restart invalidate the grant. Recovery enable remains explicit; every exact diagnostic still requires its separate one-use approval. CLI and Slint consume daemon terminal status, not an optimistic local toggle. Selection grants no screen, source-write or unrestricted shell permission.

The source is based on `fc061a3`. The read-only installed-version check found `current` at `0.1.0-e0dbb2a2e9cc`, binary SHA-256 `289b431d38cd2bfe0977df6574b24c22b53334f1f8eee42e60b842453278b85e`; no installed executable or service was changed.

## Checks

All commands used `CARGO_TARGET_DIR=/dev/shm/dope-agent-project-knowledge-target`, two build jobs and zero dev/test debug info unless shown otherwise.

- `cargo fmt --all` and `git diff --check`: passed.
- `cargo test --offline terminal_is_ready_on_selection_and_recovery_enable_is_epoch_bound -- --nocapture`: 1 passed. It verifies ready selection, revoke, denied recovery enable, successful recovery enable and stale epoch rejection.
- `cargo test --offline terminal_ -- --nocapture`: 11 passed. This includes actual bubblewrap 0.9.0 / cgroup fixture checks for host-path, network and workspace-write denial, nested-mount rejection, output/timeout limits and detached descendant cleanup.
- `cargo test --offline approved_ipc_diagnostic_runs_hostile_fixture_inside_sandbox_without_saving_output -- --nocapture`: 1 passed through IPC and the actual OS sandbox; the fixture's outside sentinel, unrelated brain marker, network and workspace write stayed inaccessible.
- `cargo test --offline ipc::tests::revoking_ -- --nocapture`: 2 passed for revoke during exact approval and active job cancellation.
- `cargo test --offline general_and_revoked_project_never_advertise_diagnostic -- --nocapture`: 1 passed.
- `cargo test --offline missing_sandbox_keeps_project_reads_but_never_grants_diagnostics -- --nocapture`: 1 passed using an injected unsupported preflight result. This is a source fallback test, not a host-without-bubblewrap test.
- `make verify`: formatting, all-target check, strict Clippy and all-target tests passed; 372 passed, 0 failed, 8 ignored. The initial compile command used the former test name after it was renamed and therefore ran **0 tests**; it is not counted as evidence.

## Tier and limits

Source and disposable local OS sandbox: **PASS for this boundary**. Missing-sandbox fallback is **source-tested**. Native Slint interaction, live model, physical voice, disposable installed and owner-installed behavior: **OPEN**. Existing ignored tests remain unqualified. This receipt does not establish a fresh native desktop or installed release. The next prompt may proceed from the source/OS boundary; later integrated qualification must recheck approval and isolation across the full stack.

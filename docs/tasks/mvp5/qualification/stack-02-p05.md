# Stack 2 P5 — owner controls and bounds

Status: **source and isolated IPC PASS**, 2026-12-26. Base revision: `2f832e1` (accepted P4). Worktree branch: `codex/mvp5-stack2-run`. Native desktop use is unqualified.

## Change and checks

The same-user CLI/IPC path now offers bounded `memory search`, revision-checked `memory correct`, and the existing one-use same-socket confirmed `memory delete` (forget). The Slint inspector exposes search and correction while showing exact document ID, source ID, revision and lifecycle. List/search previews fit UTF-8 byte bounds. A correction names an active eligible source and replacement claim; stale revisions and invalid claims fail before commit. Forget cascades through dependent corrections, with no saved prompt cache that can restore them. Disabled mode addresses only its transient engine; private turns use disposable engines; v1 remains rejected unchanged.

Stack 2 correction limits are 2,048 claim bytes, 128 correction documents and 730-day expiry. A logical 16 MiB total JSON payload budget is checked in each write transaction; the existing 500-exchange and 40,960-byte exchange payload ceilings remain. Expiry excludes a claim from recall but is distinct from explicit forget. The logical payload cap does not bound SQLite pages, FTS indexes, journal files or backups. Deletion is not secure erasure of backups or filesystem remnants.

The bounded read-only P5 subagent review identified count/age/total limits, provenance display, preview framing and rollback checks. Those findings informed the implementation and tests.

Commands run from this isolated worktree:

- `cargo fmt` and RAM-backed `cargo test --no-run` — PASS.
- Focused count/age, total-budget and correction/search/forget IPC tests — PASS.
- RAM-backed `cargo test --quiet` — 172 passed, 0 failed, 5 ignored.
- RAM-backed `make verify` (`cargo fmt --all`, `cargo check --all-targets`, strict `cargo clippy --all-targets`, `cargo test --all-targets`) — PASS; the same 172 tests passed, with 5 asset/device tests ignored.
- `git diff --check` — PASS.

Fixtures use disposable SQLite stores and an isolated Unix socket. Tests cover correction source/revision display, next-search invalidation, forget after correction and restart, denial, stale/invalid commands, transaction rollback, expiry, storage caps, private absence, disabled-mode no-disk operation and legacy-file rejection. Slint source compiles; no native desktop, live model, owner database or microphone was used.

## Gate and next dependency

P5 source gate: **PASS**. P6 may begin. Stack 3 remains held until the full Stack 2 gate is accepted.

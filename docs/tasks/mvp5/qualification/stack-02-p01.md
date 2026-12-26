# Stack 2 P1 — versioned FTS foundation

Status: **source and isolated-fixture PASS**, 2026-12-26. Base implementation revision: `0f410a2` (Stack 1 P4); prompt-only revision: `0a5b378`. Worktree branch: `codex/mvp5-stack2-run`. This receipt records P1 only and does not release live-model, desktop or installed gates.

## Change and evidence

The engine now creates version 6 or upgrades an exactly validated version-5 file in one SQLite transaction. It adds nullable expiry metadata and a derived FTS5 table containing user request text only. Existing IDs, timestamps, metadata and raw payload bytes remain unchanged. Normal insert, retention and forget update documents and FTS in the same transaction. Reopen validates the exact schema and primary rows, then rebuilds a mismatched derived index transactionally. V1 and unknown files remain rejected.

The read-only subagent review identified the version-5 compatibility, shadow-schema, rollback and row-preservation risks before gate acceptance. Its findings were incorporated into the checks below.

Commands run from this isolated worktree:

- `cargo fmt` — PASS.
- `CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target TMPDIR=/dev/shm/dope-agent-stack2-tmp CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 RUSTFLAGS='-C debuginfo=0' cargo test context::engine --quiet` — 11 passed, 0 failed.
- Same environment with `cargo test --quiet` — 155 passed, 0 failed, 5 ignored.
- `git diff --check` — PASS before commit.

The first build attempt used a new local target directory and stopped before tests because the root filesystem was full. Only that newly generated target was removed with `cargo clean --target-dir`; the successful checks used temporary memory storage. No owner database, service, screen, microphone or live model was accessed.

Fixture class: temporary private version-5 files built from the accepted Stack 1 DDL, fresh version-6 files and disposable in-memory engines. Fixtures include deleted ID gaps, tied timestamps, a tool-backed row, Unicode request text, maximum request length and assistant-only text. Tests compare every version-5 primary field and payload bytes before/after upgrade, verify the next ID, lexical FTS results, absent assistant/private text, retention and forget consistency, exact schema rejection, rollback after injected migration failure, and index rebuild without primary-row changes. Bundled SQLite FTS5 capability is checked at engine startup; no external SQLite or vector database is used.

## Gate and next dependency

P1 source gate: **PASS**. The index is derived candidate data; expiry and eligibility must be checked again when retrieving or using records. P2 owns bounded safe queries and ranking. This is not a provider-tokenizer, live-model, installed-service or native-desktop claim.

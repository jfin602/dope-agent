# Stack 2 P4 — correction provenance and invalidation

Status: **source and fake-provider PASS**, 2026-12-26. Base revision: `ce17e0b` (accepted P3). Worktree branch: `codex/mvp5-stack2-run`. Owner-facing controls remain P5.

## Change and checks

`ContextEngine::correct` accepts an explicit source ID, expected revision and bounded user claim. It keeps source bytes unchanged, marks the source superseded, inserts a typed correction with source-ID provenance and next revision, removes the old FTS row and indexes the replacement in one transaction. A later correction may target the active correction, creating an attributable revision chain. Retrieval and candidate recheck require an eligible source lineage; expired ancestors hide descendants without deleting provenance. The prompt labels correction text `source=user_correction` and includes its source ID as untrusted user evidence. There is no model-facing correction tool or IPC command in P4.

`forget` deletes a source and its correction descendants plus derived FTS rows in one transaction. Exchange retention uses the same cascade, preventing an orphaned correction when the 500-exchange bound removes its source. The existing version-6 schema fingerprint is unchanged: correction records use its typed document fields and validated JSON payload. Open and rebuild validate correction payloads, parent revision and supersession, then derive FTS only from eligible active records. No version migration was needed for this boundary.

The bounded read-only P4 subagent review identified the hard-coded exchange paths, retention cascade, stale candidates and correction label. All were addressed before gate acceptance.

Commands run from this isolated worktree:

- `cargo fmt` and `cargo fmt --check` — PASS.
- `CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target TMPDIR=/dev/shm/dope-agent-stack2-tmp CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 RUSTFLAGS='-C debuginfo=0' cargo test correction --quiet -- --nocapture` — 2 passed, 0 failed. The exact fake-provider correction test is also in the full suite.
- Same environment with `cargo test --quiet` — 167 passed, 0 failed, 5 ignored.
- `git diff --check` — PASS before commit.

Fixture class: disposable SQLite `:memory:` engines, a private temporary database and local fake HTTP provider. Tests cover old claim absence from search and next prompt, replacement source/ID/revision label, successive corrections, stale candidate and revision rejection, source-forget cascade, expiry retaining provenance while excluding recall, failed correction/forget rollback and reopen consistency. Private turn isolation remains covered by the existing full suite. No owner database, live model, desktop or microphone was used.

## Gate and next dependency

P4 source gate: **PASS**. P5 must expose the correction through same-user controls and enforce total store bounds before P6 activity work. SQLite forget does not erase backups or filesystem remnants.

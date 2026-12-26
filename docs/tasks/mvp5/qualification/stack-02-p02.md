# Stack 2 P2 — eligible ranked retrieval

Status: **source and isolated-fixture PASS**, 2026-12-26. Base revision: `8d60b03` (accepted P1). Worktree branch: `codex/mvp5-stack2-run`. P3 prompt integration remains a separate boundary.

## Change and checks

`ContextEngine::search_recall` accepts at most 512 query bytes, eight distinct alphanumeric terms of at most 64 bytes each, 64 SQL candidates and eight copied results. User text becomes quoted literal FTS terms, never FTS operators or SQL. The joined SQL filters kind, normal scope, direct user source, revision, active lifecycle, canonical unexpired timestamp and tool-backed policy before lexical ranking and limits. Current records have one scope/source and neutral importance, so FTS5 lexical rank then newer stable ID is the documented deterministic order. FTS row IDs are unique; answers and tool payloads are not returned. `eligible_recall` rechecks ID, revision and policy when an immutable snapshot later uses a candidate. Recent exchange reads now apply the same expiry/revision eligibility, closing a bypass around search.

The read-only P2 subagent review identified query syntax, recent-history expiry, pre-rank eligibility, fixed time and tool-backed hazards. These were addressed before gate acceptance.

Commands run from this isolated worktree:

- `cargo fmt` and `cargo fmt --check` — PASS.
- `CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target TMPDIR=/dev/shm/dope-agent-stack2-tmp CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 RUSTFLAGS='-C debuginfo=0' cargo test context::engine --quiet -- --nocapture` — 14 passed, 0 failed. One observed isolated search was 3.50 ms for 22 documents; a capped 500-document search was 2.21 ms. These are single fixture observations, not latency guarantees.
- Same environment with `cargo test --quiet` — 158 passed, 0 failed, 5 ignored.
- `git diff --check` — PASS before commit.

Fixture class: disposable SQLite `:memory:` engines and private temporary files; no owner database or live model. Tests cover a relevant statement beyond the 16-recent window, Unicode/case lookup, punctuation and FTS operator-looking input, deterministic repeat order, same timestamps, bounded output, 500-document work bound, expired/malformed-expiry/superseded/deleted records, revision invalidation and tool-backed exclusion. An assistant-only marker never appears in returned user evidence. Private-text absence from normal durable search remains covered by P1.

## Gate and next dependency

P2 source gate: **PASS**. Retrieval is an engine API; P3 must use its recheck result in bounded normal text and voice prompt snapshots. Search ranking is lexical and deterministic within the current normal-scope, direct-user exchange schema; topic routing and other source/importance classes remain held. No live-model, native-desktop or installed claim is made.

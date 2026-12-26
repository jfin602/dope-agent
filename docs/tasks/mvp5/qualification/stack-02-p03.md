# Stack 2 P3 — bounded prompt snapshots

Status: **source and fake-provider PASS**, 2026-12-26. Base revision: `0d6a009` (accepted P2). Worktree branch: `codex/mvp5-stack2-run`. P4 correction lifecycle remains a separate boundary.

## Change and checks

Normal text and streamed voice now take one copied turn snapshot from eligible recent exchanges and rechecked ranked recall. The engine mutex covers search, eligibility recheck and the recent copy; it is released before formatting, provider traffic, tools and approval. Private turns use only their disposable engine. Recalled text is a user-role message labeled untrusted with document ID, direct-user source, time and uncertainty. It never supplies a system instruction or a previous assistant answer. A recent document appears once: its complete pair takes precedence when it fits, and its user-only recall copy can fit when its answer is too large.

The formatter keeps the trusted system message and complete latest request. It tries ranked older recall and then recent complete pairs, skipping oversized optional items while considering smaller later ones. Request-fit checks serialize the body the provider sends, including model, message formatting, relevant tool schemas, current matched call/results, streaming fields, output reserve and headroom. Continuations may remove whole lower-priority optional groups; they never split required call/result protocol. A required overflow returns `InvalidInput` before provider contact. The byte count is a conservative local estimate, **not a provider tokenizer guarantee**.

The bounded read-only P3 subagent review identified pair integrity, provider-body parity, stale eligibility and lock lifetime as main risks. The implementation and fake-provider checks address those source risks. Existing cancellation, failed-turn, private and tool protocol tests were rerun.

Commands run from this isolated worktree:

- `cargo fmt` and `cargo fmt --check` — PASS.
- `CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target TMPDIR=/dev/shm/dope-agent-stack2-tmp CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 RUSTFLAGS='-C debuginfo=0' cargo test normal_and_streamed_requests_receive_bounded_labeled_recall --quiet -- --nocapture` — 1 passed. One 22-document fixture assembled a 1,924-byte JSON message snapshot in 1.39 ms; this is one isolated observation, not a latency guarantee.
- Same environment with `cargo test --quiet` — 164 passed, 0 failed, 5 ignored.
- `git diff --check` — PASS before commit.

Fixture class: disposable SQLite `:memory:` engines and local fake HTTP providers. New tests cover old relevant evidence in exact text and streamed requests, omission of unrelated archive content and assistant-only recall, label and role, duplicate source ID, Unicode latest request and explicit fit failure, oversized optional skip, tool-backed exclusion, paired tool-result overflow without commit and engine mutex availability during provider wait. Existing tests cover private absence, cancellation, failed continuation and approval paths. No owner database, live model, desktop or microphone was used.

## Gate and next dependency

P3 source gate: **PASS**. P4 may add correction provenance and invalidation. The snapshot currently supports completed exchange documents; activity routing, desktop evidence and model tokenizer qualification remain outside this boundary.

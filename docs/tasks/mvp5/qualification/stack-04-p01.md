# Stack 4 P1 — interactive-first reasoning coordinator

Status: **source/fixture PASS; real-provider, native desktop, physical voice and installed gates OPEN**, 2026-12-26. Base revision: `1b6e2a5` (Stack 4 prompts), which includes Stack 3 P5 `ee9f536`. Branch: `codex/mvp5-stack4-run`. This receipt belongs to the P1 commit, whose hash is reported in the next receipt rather than embedded recursively.

## Visible result and boundary

Text and finalized voice Ask use one admission lane for the configured reasoning model. Ready interactive turns take priority over queued observation and consolidation work. Equal-priority turns keep arrival order. Queue capacities are eight interactive and two per background kind; a background waiter expires after five seconds and its later worker has a capped retry-delay policy. The coordinator reports lane state, counts and longest queue wait through `dope-agent reasoning status` without prompt content. The existing model turn deadline bounds a complete interactive turn to 240 seconds and each provider request to 120 seconds; this is a source limit, not measured latency. P6 must choose a shorter observation unit budget and recheck permission and freshness between retries.

The old turn-wide mutex is removed. The coordinator holds its mutex only for short queue state changes; context transactions and their mutex are released before model, screen, approval and client-status waits. Turn IDs remain independently cancellable while queued. A complete provider response frees the lane even when its answer is invalid. A cut-off response or cancelled stream leaves the lane **settling** and rejects competing inference until backend completion is separately observed. The only settlement confirmation hook in P1 is a test fixture; production has no unsafe timeout that reopens an uncertain lane. Recovery from a truly uncertain live transport requires a later qualified provider-idle signal or daemon/operator recovery, not an automatic competing Ask.

An owner correction or forget can run during model I/O. An in-process authority epoch rejects an Ask commit if context changed after its snapshot, so a stale model answer cannot restore forgotten content. The coordinator still serializes Ask commits in provider order. A streamed provisional delta already shown to a client cannot be recalled; the stale exchange is rejected before durable commit.

## Checks and evidence level

- `cargo test inference::coordinator --quiet` — focused coordinator fixtures passed.
- `cargo test owner_forget_during_model_io_rejects_stale_exchange_commit --quiet` — passed with an isolated SQLite store and fake HTTP provider.
- `cargo test competing_asks_commit_in_provider_order_without_holding_context_lock --quiet` — passed with two fake HTTP requests and an isolated SQLite store.
- `cargo test streamed_done_with_invalid_answer_settles_but_missing_done_does_not --quiet` — passed with fake SSE responses.
- `make verify` — formatting, all-target compile, strict Clippy and all source tests passed; 213 passed, 0 failed, 5 intentionally ignored native/device/asset tests.
- `cargo test --all-targets --quiet` — confirmed the exact 213/0/5 final count.
- `git diff --check` — PASS after source changes.

Fixtures cover queued interactive priority, an already running background unit, queue capacity and wait expiry, retry-delay bounds, queued cancellation, shutdown, unknown transport settlement, malformed complete response settlement, SSE terminal versus missing terminal, ordered exchanges, owner forget during model I/O, and no context mutex during that I/O. Existing IPC approval, exact-turn cancellation, private-turn, speech and screen-turn tests remain in the suite. Read-only review identified transport-versus-semantic settlement, owner memory-edit races and shutdown wakeup gaps; these were repaired. Its final pass found no blocker in those focus areas and suggested the SSE settlement fixture, now included.

No background event source, capture worker, derived record or new model instance is enabled by P1. Queue timings are fixture measurements only. No owner database, live screen, microphone, provider load, installed service, deployment or network push was used. P2 depends on this single-lane admission and must keep off/private/expired/hidden states from queueing capture work.

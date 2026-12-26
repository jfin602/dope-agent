# Stack 2 P6 — living activity context and source handoff

Status: **source and fake-provider PASS**, 2026-12-26. Base revision: `841b0ea` (accepted P5). Worktree branch: `codex/mvp5-stack2-run`. This receipt is included in the P6 commit, so its own hash is reported by `git log` and in the orchestrator's handoff rather than embedded recursively here.

## Change and checks

The same `ContextEngine` now derives a bounded, read-only activity projection for each normal Ask. Explicit topic words route to eligible `(id, revision)` evidence; recent pairs are limited to that topic. An older topic match is labeled uncertain, while an unnamed ambiguous reference asks the owner to name the topic. The projection distinguishes new, continuing and returning activity without a chat selector, topic table, background job or model-authored write. Explicit user objectives are retained as untrusted evidence with completion unknown. Duplicate claim text coalesces. Superseded text may route an old topic name through its provenance edge to the current correction, but only the active eligible replacement reaches the provider.

At the 500-exchange/128-correction store ceiling, indexed recall now checks all bounded matches before rank/cap and returns at most eight. Candidate rechecks follow only the selected document's ancestry by primary key. This keeps expiry, correction and forget checks in force while avoiding a full-store recursive lineage build for each candidate. A fake provider receives the same snapshot selection for text and finalized streamed voice. The engine lock is dropped before model or approval work; the latest user request and exact provider-body budget check remain in the P3 path.

The bounded read-only P6 subagent review identified two central risks: unrelated recent B turns leaking into an A return, and an active correction losing A's lexical keyword. Both have captured-prompt fixtures. No desktop observation, app activity inference, second memory store or action authority was introduced.

Focused fixture results:

- A → B → A captured provider request contains A evidence and the complete latest request, with no B-only answer or request. Text and streamed voice share this selection.
- A correction whose replacement omits the old topic word is routed through provenance; the old claim and answer do not reach the provider. Expiry, forget and stale revision remove it from eligible projection and FTS. Persistent reopen retains the current correction; a fresh disabled-mode transient engine starts empty.
- Ambiguous unnamed and two-topic references ask for clarification. Tied timestamps use stable ID order. An explicit objective is labeled as having unknown completion. Private turns remain isolated by the existing disposable-engine fixture; v1 remains rejected by the full suite.
- A 71-match fixture with 70 expired entries still finds the one eligible source. The 500-document fixture returns eight or fewer entries. One measured isolated run took 25.6 ms for indexed search, 0.4 ms for eight candidate rechecks and 32.8 ms for projection; a two-document return took 1.3 ms for projection and 0.09 ms to serialize a 735-byte snapshot. These are fixture observations, not latency guarantees or a live-model benchmark.

Commands run from this isolated worktree with RAM-backed Cargo output (`CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target`, `TMPDIR=/dev/shm/dope-agent-stack2-tmp`, two build jobs, incremental off, debug info off):

- `cargo test activity_projection -- --nocapture` — 4 passed; metrics above.
- Focused fake-provider correction and tied-timestamp tests — PASS.
- `make verify` (`cargo fmt --all`, `cargo check --all-targets`, strict `cargo clippy --all-targets`, `cargo test --all-targets`) — PASS; 180 passed, 0 failed, 5 intentionally ignored asset/device tests.
- `git diff --check` — PASS.

All tests use disposable SQLite stores, an isolated Unix socket or a fake local HTTP provider. No owner `memory.db`, real model, live desktop, microphone, service restart, installation, deployment or network push was used.

## Stack 2 gates and handoff

| Gate | Accepted commit | Result |
| --- | --- | --- |
| P1 versioned FTS foundation | `8d60b03` | Source PASS |
| P2 eligible ranked retrieval | `0d6a009` | Source PASS |
| P3 bounded prompt snapshots | `ce17e0b` | Source and fake-provider PASS |
| P4 correction lifecycle | `2f832e1` | Source and fake-provider PASS |
| P5 owner controls and bounds | `841b0ea` | Source and isolated IPC PASS |
| P6 living activity context | This receipt's containing commit | Source and fake-provider PASS |

Stack 2 is **source-qualified**. Installed desktop, physical voice, live-model relevance and latency remain separate evidence. Stack 3 is **held, not started**; its observation permissions, capture and scheduling work need their own authorization and qualification.

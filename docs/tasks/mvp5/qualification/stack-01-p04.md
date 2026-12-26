# S1-P4 qualification — private turns and Stack 1 handoff

Status: Stack 1 source/isolated-fixture PASS; live-model, native desktop and installed acceptance remain open. Baseline: S1-P3 commit `fd7a028722573ca8a4a5fa03e2ab2d15fcad5d25`. This receipt travels with the S1-P4 commit.

## Scope and setup

Added explicit `PrivateAsk` and `PrivateAskStream` owner-IPC requests. CLI `ask --private` and the Slint **Private next** control select them. A private request creates one disposable instance of the same version-5 engine, sees no normal documents, runs the existing grant/tool/approval/cancellation checks, and drops its instance after settlement. The normal engine is never written by a private turn. Existing `MemoryList` and confirmation-gated `MemoryDelete` now inspect and forget IDs in the active new store. Disabled mode addresses its transient engine and does not open an older disk file. Removed production mutable `AgentContext` append operations; it now formats a per-turn snapshot copied from the engine.

Tests use `tempfile` private directories, SQLite `:memory:`, loopback fake HTTP providers and an isolated Unix socket. No real agent home/database, model, microphone, screen, installation, service restart or action launch was used. The bounded selected-file and write-tool tests use only test files. The source logging review found no prompt/answer fields in tracing; streamed private turn logs carry only turn ID and elapsed time. No file logging is implemented. Live journal inspection remains unqualified.

## Commands and results

- `cargo fmt && cargo test -q` — PASS after private IPC and inference tests (150 passed, 5 existing asset/device tests ignored at that point).
- `cargo test private_cancel_and_denied_action_leave_normal_engine_unchanged -- --nocapture` — PASS.
- Initial `make verify` — FAIL at Clippy's eight-argument limit for `ask_selected_inner`; no source gate was accepted then. Grouped turn ID and privacy into `AskMode`.
- Final `make verify` and a repeat `make verify -s` after the last source edit — PASS: formatting, all-target check, strict Clippy, and all-target tests (151 passed, 5 ignored).
- `git diff --check` — PASS. Relative links in changed Markdown were checked after this receipt was added; no missing targets. Existing committed conflict markers in `README.md` and `docs/ROADMAP.md` were reconciled to the approved Stack 1 scope during the documentation update.

Fake-provider and IPC fixtures prove private text and streamed answers do not receive normal history or appear in the next normal prompt, active engine, persisted database bytes or restarted document list. The disabled path creates no disk file. Private cancellation settles without a record; a denied open retains the normal engine unchanged. New-store forget is immediate, survives restart and leaves context unchanged on transactional deletion failure. Other source tests cover tool-backed exclusions, complete latest request or budget error, request ordering, action approval and a free engine mutex during blocked provider/approval work. A synthetic v1 file is rejected without changing its bytes.

## Handoff and remaining limits

Stack 1's source gate is satisfied: one normal authority, bounded fresh schema, safe legacy rejection, enabled/disabled parity, private isolation and new-ID inspect/forget. The code has exchange documents only; correction, FTS retrieval, topic return and other document kinds belong to Stack 2. There is no observed local-model, physical voice, desktop interaction or installed restart proof for this new source. The owner's real v1 file remains untouched and would prevent enabled startup until a separately authorized backup and retirement action. Stack 2 needs its own scoped prompt and gate; no later stack was started.

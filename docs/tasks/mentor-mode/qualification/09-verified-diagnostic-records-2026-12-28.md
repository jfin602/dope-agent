# Task 09 follow-up — verified diagnostic records

Date: 2026-12-28. Branch: `codex/mentor-integration`. Parent: `accb6a8`. Result: **PASS for source and disposable local OS fixture; OPEN for native desktop, live reasoning model, physical voice and installed service**. This completes the verified-diagnostic portion left open by the earlier Task 09 owner-note receipt. The earlier receipt remains historical evidence.

## Contract and evidence

- The sole per-brain context engine now uses schema version 10 for a compact `diagnostic` document. Version 9 upgrades without rewriting primary records. An injected pre-commit failure rolled the version marker back and retained original rows; an 8→9→10 fixture preserved IDs and FTS.
- A diagnostic document is constructed from the fixed command and native sandbox result after an approved, completed, current project turn. It contains command/profile, exit or signal, elapsed time, truncation and pinned root path/device/inode. It contains no stdout, stderr, model summary or answer. A failed test exit is an executed outcome, not a mastery claim.
- Validation rejects unknown commands, changed summaries and malformed metadata on open. Retention keeps the latest 128 outcomes. Owner inspection/search/forget work through the selected brain. Topic recall uses only the selected brain and the currently pinned root identity; records from an older source root remain inspectable but do not enter a new prompt.
- The disposable IPC/mock-model fixture approved `cargo test --locked --offline` against a hostile Rust project. The native sandbox denied outside-sentinel and unrelated-DB reads, inherited secret environment access, source writes and TCP access. The resulting project DB held one verified outcome and no stored terminal output or tool-backed exchange.

## Commands and result

`CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target cargo test context::engine -- --nocapture` passed after the migration test was updated. `CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target cargo test approved_ipc_diagnostic_runs_hostile_fixture_inside_sandbox_without_saving_output -- --nocapture` passed. `CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify` completed formatting, all-target check, strict Clippy and tests: **352 passed, 0 failed, 8 ignored**. The ignored cases require a live or synthetic display/device. No real user database, installed daemon, microphone, screen or reasoning model was accessed.

## Remaining qualification

Task 10 must qualify the complete General/A/B flow and document native UI, voice, live model, installed service and resource evidence separately. Source and local OS fixture results do not establish those tiers.

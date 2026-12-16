# F1 — capability routing qualification

Disposition: **PASS — source/mock and isolated commit-candidate evidence only**, 2026-12-16.
Starting HEAD: `be28b50d47b3a847b1526cb4387973b73793da50`. Original owner state is captured in `orchestration-progress.md`; the resulting commit SHA will be recorded there after commit creation.

## Change and original-question outcome

The exact “Can you open files? What tools are available to you?” question now returns a trusted local capability answer through the shared ordered Ask path. No provider connection, tool invocation, file read or approval occurs. The answer is built from the existing four tool definitions and explicitly describes selected-file access, the limited system facts, URL/app approval, selected-destination write approval, and byte limits. It distinguishes available capabilities from this action-free reply and says no read file/destination is selected when appropriate. The completed answer uses the existing cancellation check and opt-in persistence path; no second Ask is introduced.

Recognition is intentionally bounded to explicit capability formulations and file-opening phrases, rather than a general semantic intent classifier. A selected-file action still requires a successful read and matched tool result. Real URL/app requests retain open; ordinary system inspection retains inspect. Capability queries with selections describe them without opening even a nonexistent file. No new model-facing tool, dependency, file browser or permission is introduced. Authoritative wording lives next to the request tool schemas; the owner's system/voice prompt work is preserved without inclusion in the commit.

## Checks

| Command / fixture | Result |
| --- | --- |
| Starting `cargo fmt --all -- --check` and `make verify` | PASS: 147 passed, 0 failed, 5 ignored |
| Deliberate `rustfmt --edition 2024 src/inference/mod.rs src/inference/request.rs` | Only the two task-touched source files formatted |
| `cargo fmt --all -- --check` | PASS |
| `cargo check --all-targets` | PASS |
| `cargo test --all-targets f1_` | PASS: 4 passed, 0 failed, 152 filtered; example targets zero tests |
| `make verify` in working tree | PASS: formatting, check, strict Clippy, 151 passed, 0 failed, 5 ignored |
| `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target make -C /tmp/dope-f5-bjbl61e9/F1-boundary verify` | PASS on isolated HEAD plus only F1 source changes: 140 passed, 0 failed, 5 ignored |
| `git diff --check`; owner-change separation | PASS; task-only candidate leaves original additions/deletions outside commit and all other original files byte-identical |

The four focused tests exercise multiple cases: original question and bare “open files”, CLI/text and streamed voice Ask, no provider connection and no provisional chunks, exact-turn settlement, selection without read/write, a two-request selected-file read, URL/app routing, system inspection, and hostile unselected read rejection. The full suite retains approval, persistence, streaming and safety regression coverage. Eight example targets contain zero tests.

Evidence logs: `/tmp/dope-f5-bjbl61e9/{baseline-verify,F1-check,F1-focused,F1-verify,F1-boundary-verify}.log`. The isolated candidate excludes all 19 original modified files' unrelated edits and all 8 original untracked paths. Only task-owned changes in two source files and new receipts are eligible for staging.

## Limits

This resolves the original question locally; it is **not live-model completion or reasoning-budget proof**. No live provider, native GUI, audible TTS, physical microphone/speaker or installed-service acceptance was run. The five ignored native fixtures were not activated. Historical P4/P7/C7 receipts and the MVP 4.1 learner checkpoint remain unchanged.

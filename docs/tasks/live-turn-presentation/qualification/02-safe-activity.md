# Live turn presentation 02 — safe streamed activity

Status: **source/fixture PASS; native, live and installed tiers OPEN**, 2027-01-01. Base: `282a3785accac3672090b1e7c60673bc7bbd3f52`. Head: the `transcript 02: stream safe turn activity` commit containing this receipt, on `codex/live-turn-presentation` in `/home/jfin/.codex/worktrees/live-turn-presentation/dope-agent`.

## Boundary and observed flow

- The inference loop emits a closed, payload-free `TurnActivity` enum only after admission and validation checks. A checked proposal, requested approval, decision, attempted execution and actual result have distinct phases. A malformed or disabled call yields a generic rejection; a denial, expiry or cancellation never yields a Started phase. Tool-bearing rounds can delay answer text until the tool work completes.
- The daemon writes activity on the same serialized IPC stream as answer frames, with the same turn ID, ordered event IDs, frame limit and cancellation/deletion fence. The client checks IDs before dispatch. The Slint callback then checks the displayed turn ID, generation, scope, cancellation and active state. The current Working detail holds at most 32 fixed-label lines and 2048 bytes in RAM. No model text, arguments, results, paths, approval tokens or file contents are formatted into these labels.
- Provisional model messages are ignored by the desktop's Working and speech paths. The separate neutral acknowledgement cue remains. Only answer text enters the answer speech queue. The export and context-engine implementations were not edited.

## Checks and positive/negative assertions

- `cargo fmt --all`: passed.
- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo test activity_ -- --quiet`: 11 passed before the added expiry fixture. Static labels, bounded RAM detail, ordered/fragmented activity frames, rejected duplicate frames and stale turn/scope/cancelled UI callbacks passed.
- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo test streamed_ -- --quiet`: 10 passed before the added expiry fixture. Checked read/inspect and denied write stream behavior passed.
- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo test -- --quiet`: **463 passed, 13 ignored, 0 failed** after all fixes. This includes fake-provider read, inspect, open and write turns; granted, denied and expired approval; cancellation during approval; tool failure; malformed call rejection; fragmented and duplicate IPC frames; exact final answer; existing export and voice fixtures. A prior full run had one Mentor fixture failure because it assumed the first frame was content. The fixture was corrected to skip typed activity while measuring the first content event; the subsequent full run passed.
- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo clippy --all-targets -- -D warnings`: passed after final edits.
- `git diff --check`: passed. The staged diff and `git diff --cached --check` are checked immediately before the commit.

The fake-provider fixtures assert exact included and excluded phases: a checked read/inspect reports Started and Succeeded without the selected file marker; approved write reports Approved before Started before Succeeded; denied open/write and timed-out or cancelled write never report Started and create no file; a failed read reports Failed without payload. The actual IPC denial fixture verifies approval remains separate from the activity stream and the final response still arrives. The client rejects out-of-order event IDs before dispatch. Existing saved-turn/export tests passed, and no path from `TurnActivity` reaches the context-engine or Markdown renderer; this is source and fixture evidence, not a byte comparison against an installed build.

## Evidence boundary and OPEN items

Checks used source, disposable provider/socket/file/database fixtures. They did not exercise an interactive Slint display, a loaded model, real audio or screen devices, the installed service, the owner's profile or product latency. The existing experimental Mentor provisional generator remains disabled; desktop text/speech presentation now ignores its provisional event. Boundary 03 must qualify the combined UI and saved/export flow at the available tiers and reconcile status prose. No real agent/project database, model load, physical device, service restart, installation, deployment or network push was used.

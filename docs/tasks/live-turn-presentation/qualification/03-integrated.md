# Live turn presentation 03 — integrated qualification

Status: **source/fixture PASS; disposable Slint component checks PASS; interactive native, live and installed tiers OPEN**, 2027-01-01. Base: `17e59c0acc55cf400576e5f29c48708af904d943`. Head: the `transcript 03: qualify live turn presentation` commit containing this receipt, on `codex/live-turn-presentation` in `/home/jfin/.codex/worktrees/live-turn-presentation/dope-agent`.

## Ordered boundaries

1. `282a3785accac3672090b1e7c60673bc7bbd3f52` — `transcript 01: group live turns in Slint` — [01 receipt](01-turn-shell.md).
2. `17e59c0acc55cf400576e5f29c48708af904d943` — `transcript 02: stream safe turn activity` — [02 receipt](02-safe-activity.md).
3. This receipt and product-status prose — `transcript 03: qualify live turn presentation` — scoped documentation commit after the integrated gate.

The course checkpoint remains MVP 4.1. This worktree was created from `c4164be3ea64e85325ca895bec1976263ac5328e`; the owner checkout was not edited.

## Complete affected-flow review

- The daemon's selected brain/chat/turn admission and inference validation precede typed activity emission. A checked tool proposal, approval, attempted execution and observed result remain separate. The same emission fence protects activity and answer deltas; IPC serializes the frames and the client rejects the wrong turn or nonconsecutive event ID before delivery.
- The desktop rechecks generation, displayed turn ID, brain scope, cancellation and active state on the UI thread. Chat/brain switch and private closure clear current details. Retained rows preserve details only for the matching in-session turn key; saved text remains authoritative and restart reload invents no old work log. Current UTC time, saved UTC time and monotonic elapsed labels have distinct sources.
- The disclosure stays present during approval and uses distinct Working, Awaiting approval, Settling, Failed and Finished states. Only verified successful completion collapses it. The answer renderer remains below the divider with its existing copy and speech controls. Provisional model text is ignored by Working and speech; only classified/final answer text enters the answer speech queue.
- The closed activity enum and fixed display labels have no field for provider reasoning, tool arguments/results, selected paths, file contents, approval tokens or secrets. Details are capped at 32 lines and 2048 bytes in desktop RAM. No activity writer reaches the context engine or Markdown renderer. The export source files are unchanged from boundary 01.

## Commands, results and assertions

- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target make verify`: passed. It ran `cargo fmt --all`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --all-targets`: **463 passed, 13 ignored, 0 failed** in the main test binary; all seven example test binaries passed with 0 tests each. Formatting introduced no source changes.
- Four separate `xvfb-run -a -s '-screen 0 1280x800x24' env CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo test <name> -- --ignored --exact --quiet` commands passed, one test each: `desktop::tests::slint_turn_disclosure_never_labels_unsettled_states_finished`, `desktop::chats::tests::private_closure_clears_visible_details_and_retained_text_is_unchanged`, `desktop::chats::tests::chat_switch_does_not_attach_old_turn_to_the_new_chat`, and `desktop::projects::turn_presentation_tests::brain_switch_discards_the_visible_old_turn`. These are disposable Slint component state checks, including long Unicode answer retention and privacy at switch/closure.
- `git diff --exit-code 282a3785accac3672090b1e7c60673bc7bbd3f52 -- src/context/engine/export.rs src/desktop/chats/export.rs`: passed; exporter implementations did not change. The full-suite export fixture asserts preview bytes equal saved file bytes. Source routing keeps activity out of both. This is not an installed-build byte comparison.
- `git diff --check`: passed before staging. The staged documentation diff and `git diff --cached --check` are inspected immediately before this commit.

The full suite and preceding focused receipts exercise text and streamed/finalized voice paths; saved reload and restart, A→B→A and General/project separation, private closure, bounded activity, granted/denied/expired approval, tool error, cancellation and uncertain settlement. Source review confirms hiding does not clear client details and the disclosure remains in the layout during approval; interactive hide/reopen and approval access remain native OPEN items. Negative fixtures reject stale/duplicate activity, prevent a denied or cancelled action from appearing Started, preserve exact final answer text, and keep private/work payloads out of durable/export text. No fixture timing is reported as product latency.

## Evidence limits and remaining OPEN gates

The Xvfb checks construct Slint components and assert state; they do not establish rendered interactive keyboard focus, text selection, scrolling, Mini/Extended sizing, Pin/Sticky behavior or voice-control usability on Mint/Cinnamon. Those native interaction checks remain **OPEN**. The exact loaded reasoning model, physical microphone/speaker, real screen, disposable installed build, owner profile/database migration, current installed service and product latency remain **OPEN** pending separate authorization and evidence. No real agent/project database, real audio/screen device, model load, service restart, installation, deployment or push was used. The isolated worktree is expected to be clean after this scoped commit; the owner's checkout remains untouched.

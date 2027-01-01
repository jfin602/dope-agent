# Live turn presentation 01 — grouped turn shell

Status: **source/fixture PASS; disposable Slint component checks PASS; interactive native and live tiers OPEN**, 2027-01-01. Base: `c4164be3ea64e85325ca895bec1976263ac5328e`. Head: the `transcript 01: group live turns in Slint` commit containing this receipt, on `codex/live-turn-presentation` in `/home/jfin/.codex/worktrees/live-turn-presentation/dope-agent`.

## Scope and observed behavior

- Saved and current turns share a Slint request/timestamp, keyboard-capable Working disclosure and divider. The current answer retains its Markdown, copy and speech controls; saved answers retain their existing readable text presentation. The disclosure starts open and collapses only after a successful complete stream response. Its elapsed label comes from `Instant`, while saved turns show their recorded UTC timestamp without an invented old duration.
- The saved turn page carries its existing idempotency key solely for in-session UI reconciliation. Reload preserves authoritative saved text, matches details only to the same key, and does not duplicate the still-visible current turn. Chat/brain switches and private closure clear current client-only details.
- The current neutral Working text does not use `request-progress`, which can contain a provisional thought. Approval, failure and uncertain voice settlement keep distinct labels. This boundary adds no daemon work-activity event.

## Checks and assertions

- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo fmt --all`: passed.
- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo test desktop:: -- --quiet`: 33 passed, 4 ignored, 0 failed. The focused fixtures assert matching-key reload and unchanged authoritative answer text, exclusion of a duplicate current turn, UTC/monotonic formatting, stale progress rejection and failure handling.
- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo test context::engine::tests::chat_search_pages_titles_and_only_eligible_turns -- --exact`: 1 passed. The fixture asserts saved turn key and timestamp carriage and an unkeyed row remaining unkeyed.
- `CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo clippy --all-targets -- -D warnings`: passed. An earlier run caught a mutable pointer that was corrected before this gate.
- Four separate `xvfb-run -a -s '-screen 0 1280x800x24' env CARGO_TARGET_DIR=/home/jfin/.codex/worktrees/live-turn-presentation/target cargo test <exact-test-name> -- --ignored --exact --quiet` runs passed, one test each: `desktop::tests::slint_turn_disclosure_never_labels_unsettled_states_finished`, `desktop::chats::tests::private_closure_clears_visible_details_and_retained_text_is_unchanged`, `desktop::chats::tests::chat_switch_does_not_attach_old_turn_to_the_new_chat`, and `desktop::projects::turn_presentation_tests::brain_switch_discards_the_visible_old_turn`. These assert Working/approval/Settling/Failed versus Finished, long Unicode answer retention, private-detail clearance and old-turn removal on chat/brain changes. A combined ignored-test run failed because Winit cannot create two event loops in one process; separate processes passed.
- `git diff --check`: passed before staging. The staged diff and `git diff --cached --check` are checked immediately before this commit.

## Evidence boundary and OPEN items

Only source, disposable SQLite fixtures and Xvfb Slint component state were exercised. The Xvfb tests did not verify actual keyboard focus, scrolling, Mini/Extended layout or a rendered native desktop session. They do not qualify a loaded model, real audio/screen, the installed service, the owner's profile or product latency. Boundary 02 still must add display-safe tool activity and verify it through the ordered stream. Boundary 03 must exercise integrated reload, voice, export and native UI behavior to the available tier. No real agent/project database, model load, physical device, installed service, deployment or network push was used.

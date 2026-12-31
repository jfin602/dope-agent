# 02 — Bind turns and switches to one chat

## Outcome and Rust concept

Text and finalized voice turns in a disposable brain commit to the active chat. Switching chats during an in-flight turn cannot redirect a stream, approval, tool result, answer or commit. This teaches immutable request identity and state transitions under concurrency.

## Read set and ownership

Require accepted [01](01-schema-and-migration.md). Read [CHATS.md](../../CHATS.md), [VOICE.md](../../VOICE.md), [PROJECTS.md](../../PROJECTS.md), `src/protocol.rs` (Ctrl+F `ScopedAskStream`), `src/projects/selection.rs` (Ctrl+F `pub(crate) struct BrainRouter`), `src/inference/mod.rs` (Ctrl+F `commit_exchange`), `src/inference/coordinator.rs` (Ctrl+F `Settling`) and desktop/CLI Ask callers. Trace all actual entrypoints before changing protocol. One coordinator/IPC writer owns this boundary.

## Implementation boundary

- Add a daemon-owned chat selection and epoch within each brain. Scoped clients echo visible brain/chat/epoch; the daemon checks current authority and rejects stale clients before provider or memory work. Preserve legacy CLI clients with a defined active-chat default, not an unqualified implicit new chat.
- Capture immutable brain/chat lease at admission for text, streamed text, finalized voice, selected-file and tool-bearing turns. Keep action grants and approvals tied to that lease. Before emitting a late stream or committing, recheck chat membership and epoch. A chat switch waits for confirmed turn settlement or cancels and safely settles; uncertain provider transport remains `Settling`, never assumed stopped.
- Commit successful eligible pairs with the captured chat identity in one engine transaction. A delivery failure after commit can be found by stable turn identity; retry cannot silently duplicate the pair. Failed/cancelled responses are labeled unsaved. Do not hold engine or selection locks across HTTP, audio, capture or approval waits.
- Background observations and curated knowledge stay brain-scoped rather than becoming transcript turns. Jobs that derive from a chat carry source chat IDs/revisions and recheck them before commit; a chat switch cannot relabel their output as the new chat's exchange.
- Keep private requests on their existing isolated path for now; [04](04-lifecycle-and-retention.md) adds multi-turn private chats. Do not expose a partially routed UI.

## Checks and gate

Use actual IPC Ask and streamed Ask entrypoints and a fake provider, including one finalized-voice text submission. Assert exact chat IDs on committed turns, no cross-brain write, stale-client rejection before model work, switch while queued/streaming/awaiting approval, cancel and uncertain settlement, and no duplicate commit after delivery retry. Confirm Ping/status stay responsive. A raw stream frame with the old chat identity after switch is FAIL. Stop if a side effect can occur under the wrong chat or a switch claims safe settlement prematurely.

Write a receipt and commit an accepted boundary as `chats 02: bind admitted turns to chat identity`.

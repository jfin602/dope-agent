# Stack 4 P3 — separate interpretation-storage consent

Status: **source/fixture PASS; derived-record write, native desktop, real provider and installed gates OPEN**, 2026-12-26. Base revision: `3fe3971` (Stack 4 P2). Branch: `codex/mvp5-stack4-run`. This receipt belongs to the P3 commit; the next receipt records its hash.

## Owner-visible result and authority

Capture permission and interpretation-storage consent are now separate live daemon controls. Storage consent starts off on each daemon run, even when general memory is enabled. A storage grant requires a current exact selected-window capture grant, explicit same-user IPC approval, an interactive terminal confirmation for CLI use or a visible Slint confirmation, a requested duration capped by the capture grant, and a fresh 128-bit random grant identity. Piped CLI answers cannot grant it. Slint snapshots the proposed scope and duration and closes a stale confirmation on Settings reopen or permission-epoch change. CLI and Slint show separate capture and storage phases and provide independent storage pause, resume and revoke actions.

Every capture or storage permission change advances the policy epoch. Capture pause, revoke or regrant also ends storage consent; the owner must grant it again. Storage pause and revoke invalidate queued hints and in-flight capture results, and an epoch signal lets the bounded hint inbox discard a stale item before cadence or lane waits. The signal only rejects work; authoritative policy checks remain under the daemon lock. A durable derived write will require general persistence, an active capture grant, active storage consent, exact scope, current epoch and current grant identity, with a second validation after slow work. The write lease is source-qualified but has no production caller until P4/P6. There is **no automatic derived write** in P3.

Stopping capture stops new capture and later normal use of screen-derived context; stopping interpretation storage stops future derived writes and normal screen-derived recall. Neither operation deletes retained records. Explicit Forget/delete is the deletion path, to be completed for derived records in P5. A later grant does not silently reauthorize a previous grant identity or old observations. Existing ordinary memory remains usable. Private turns cannot obtain a storage write lease. These future retrieval and deletion effects have no derived records to act on yet and remain P4/P5 gates.

## Checks and limits

- `cargo test observation::capture_tests --quiet` — eight policy/capture fixtures passed.
- `cargo test observation_events --quiet` — eight event fixtures passed after queue invalidation repair.
- Final `make verify` — formatting, all-target compile, strict Clippy and all source tests passed: 225 passed, 0 failed, 5 intentionally ignored.
- `git diff --check` and scoped staged diff check — passed before commit.

Fixtures cover restart-off state, distinct random grant IDs, exact scope, capture/storage/memory/private independence, expiry, stale epoch and write lease, denied IPC approval, same-user peer credential check, non-terminal CLI denial, immediate stale queue pruning and unchanged ordinary memory tests. A fake write counter stays zero when any grant is missing. Read-only review found piped CLI approval, stale Slint confirmation and delayed queue pruning; all three were repaired, and its final bounded review found no remaining P3 consent or queue blocker. No owner database, real screen, model load, microphone, installed service, deployment or network push was used. P4 must add versioned derived records without treating this source gate as permission to enable automatic writes.

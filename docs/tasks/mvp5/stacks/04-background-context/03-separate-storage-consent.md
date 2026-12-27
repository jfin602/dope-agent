# S4-P3 — separate storage consent

Status: prepared, not executed. Continue from accepted P2 under the [whole-stack authorization](ORCHESTRATOR.md); commit before P4.

## Prompt

Read the Stack 4 index/orchestrator, P1/P2 receipts, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/CONFIG.md` and source. Inspect `src/observation.rs` (Ctrl+F `interpretation_storage_enabled`), `src/protocol.rs` (Ctrl+F `pub enum ObservationAction`), `src/ipc.rs` (Ctrl+F `Request::ObservationChange`) and Slint Settings. Add a **separate live interpretation-storage grant** with explicit same-user confirmation, exact scope, expiry and epoch. It starts off on every daemon run, with a restart-distinct grant identity rather than relying on a potentially repeated numeric epoch, even when `DOPE_MEMORY_ENABLED=true` or capture was previously granted. A durable derived write will require all three: general persistence, an active capture grant and active interpretation-storage consent. This boundary introduces no automatic write.

Expose clear owner status and pause/revoke controls through existing CLI/IPC and Slint. Explain three distinct actions: pause/revoke capture stops new capture and normal use of screen-derived context; stop interpretation storage stops future derived writes and normal screen-derived recall; forget/delete removes existing records. Revocation cancels queued/in-flight work and removes old screen-derived records from normal prompt eligibility, but does not claim to erase retained records. Retained records stay owner-inspectable/deletable; regrant does not silently reactivate prior epochs. Prior saved observations remain ineligible after restart or regrant until the owner explicitly selects them for bounded reauthorization in P5. A private turn never grants or feeds this pipeline. Settings save/restart is not the live revoke path.

## Acceptance and boundary

Isolated policy/IPC/UI-source fixtures test default-off after restart, grant-identity uniqueness across restart, independent capture/storage/memory toggles, exact scope and expiry, stale epoch/replay/denial, unauthorized peer, immediate queue invalidation and distinct status messages. Existing ordinary memory remains usable. A fake write counter stays zero when any grant is missing. No owner database, real screen or provider is used.

Write `docs/tasks/mvp5/qualification/stack-04-p03.md`. Commit only this boundary as `MVP5 S4 P3: separate interpretation storage consent`. Stop on implied consent or stale write admission; otherwise continue to P4.

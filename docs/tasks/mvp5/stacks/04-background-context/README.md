# Stack 4 — background context

Status: P1–P8 source-qualified in scoped commits and receipts; real-provider, native and installed gates remain open. P6 observation and P7 consolidation workers are fixture-only, disconnected from native capture and daemon scheduling. Invoke the [whole-stack orchestrator](ORCHESTRATOR.md) for one authorized P1–P8 run. It advances only after a passing source gate, receipt and scoped commit at each boundary.

Stack 3 ends at `ee9f536` on `codex/mvp5-stack3-run`. Its [P1–P5 receipts](../../qualification/stack-03-p05.md) establish source/fixture PASS, with final `make verify` at 204 passed and 5 ignored. It supplies daemon-owned off-by-default window grants and epochs, owner status, bounded transient X11 frames, exact-model image proof logic and on-demand foreground text/voice screen turns. Screen-intent questions and answers remain transient. The configured model was absent from the observed model list, so no real image POST or live screen capture occurred. Native window usability, X11 reply deadline/allocation, physical voice, installed behavior and latency remain OPEN.

| Prompt | Increment | Source boundary |
| --- | --- | --- |
| [P1 — interactive-first coordinator](01-interactive-first-coordinator.md) | Interactive Ask is never queued behind new maintenance work | One model lane, bounded priorities, settling and fake-provider cancellation |
| [P2 — permissioned event admission](02-permissioned-event-admission.md) | Meaningful selected-window changes can request bounded work | Visible, scoped, coalesced events; no hidden polling or unsafe native background capture |
| [P3 — separate storage consent](03-separate-storage-consent.md) | Owner chooses whether minimized interpretations may be saved | Restart-off grant, independent memory/capture gates, pause/revoke semantics |
| [P4 — versioned derived records](04-versioned-derived-records.md) | Existing context survives a derived-document schema upgrade | Transactional v6 upgrade, typed root observations, document provenance, clear cutoff, limits and rollback; no producer yet |
| [P5 — complete owner controls](05-complete-owner-controls.md) | Owner can inspect and remove derived context before automatic writes | Lineage-aware clear, selected prior-observation reuse, active/dormant delete all and derived inspect/forget |
| [P6 — bounded observation worker](06-bounded-observation-worker.md) | Consented events produce minimized, uncertain context | Tool-free model proposals, Rust validation, precommit epoch/revision checks |
| [P7 — low-priority consolidation](07-low-priority-consolidation.md) | Older eligible evidence can be summarized without taking over conversation | Attributable episode/knowledge/task proposals, idempotence, retention and interactive yield |
| [P8 — integrated source gate](08-integrated-source-gate.md) | Source behavior is reproducibly qualified for Stack 5 | Cross-boundary races, restart/forget, resource and latency fixtures, honest live gates |

## Starting authority

- `src/observation.rs` — Ctrl+F `pub(crate) fn capture_for_turn`: policy, lease, epoch and one RAM frame. `src/screen_capture.rs` — Ctrl+F `fn capture(&self, baseline`: narrow synchronous X11 source.
- `src/inference/image.rs` — Ctrl+F `pub(super) fn complete_verified`: exact configured model and two synthetic-color probes before an image request. `src/inference/mod.rs` — Ctrl+F `fn ask_selected_inner`: ordered interactive work and transient grounded turns.
- `src/context/engine.rs` — Ctrl+F `pub(crate) fn commit_exchange`: strict version-6 exchange/correction authority; new kinds require an explicit version upgrade. Ctrl+F `pub(crate) fn forget`: current correction cascade.
- `src/protocol.rs` — Ctrl+F `pub enum ObservationAction`; `src/ipc.rs` — Ctrl+F `request_stream_with_status`: same-user controls and foreground capture status acknowledgements.

Read current source and the [context](../../../../CONTEXT.md), [memory](../../../../MEMORY.md), [config](../../../../CONFIG.md), [tools](../../../../TOOLS.md), [voice](../../../../VOICE.md) and [principles](../../../../PRINCIPLES.md) contracts before implementation. The older [scheduler](../../06-background-scheduler.md) and [consolidation](../../07-consolidation-and-controls.md) drafts are historical references, not executable prompts.

## Privacy and release rule

Background observation is disabled unless general persistence, a current capture grant, separate interpretation-storage consent, a verified exact local image provider and an owner-visible capture status path all agree. P2 admits fake events for source tests but does not activate native/background capture before P3/P5/P6. A hidden/disconnected client cannot authorize silent capture. Pause/revoke stops new capture, queued/in-flight jobs and automatic recall of screen-derived records. Existing durable derived records remain available only to owner inspect/forget/delete until explicitly removed; changing consent is not a deletion claim. A regrant does not silently revive old epochs. Older uncertain observations may reenter normal context only after bounded owner selection in the active persistent engine under current capture/storage grants and a selected window with matching validated application identity; revocation removes that eligibility again. Never backfill transient Stack 3 screen turns. Raw frames/audio, clipboard, keystrokes, tool payloads and model instructions are not durable context. Only Rust-validated, minimized, provenance-bearing uncertain records may enter the one SQLite engine.

Stack 4 source qualification needs all eight boundary receipts and commits. A real configured provider's synthetic-image proof, native Mint/X11 capture, physical voice, installed service and measured live latency remain separate evidence; source fixtures never turn them into PASS. If the native X11 receive path cannot be bounded and qualified, live background capture remains disabled while source fixtures can still qualify the architecture. Stack 5 owns integrated live/installed acceptance.

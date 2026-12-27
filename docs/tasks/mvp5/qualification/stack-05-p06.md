# Stack 5 P6 — integrated context source

Status: **PARTIAL source qualification; native and external gates OPEN**, 2026-12-27. Base revision: P5 `30d41c9`; branch `codex/mvp5-stack5-run`. P7 records this boundary's commit hash.

## Connected behavior and safety repair

The grounded Ask path buffers a tool-free provider answer and checks the selected observation, source revisions, grant and authority epochs, visible client status and full native selected-window identity before IPC delivery. The final check and emission share an emission fence with observation-policy changes and memory correct, forget, clear and delete-all. A completed mutation therefore precedes either all answer bytes or an error frame; it cannot be followed by bytes from the old grounded answer. No policy or engine lock spans provider or native X11 I/O. The fence may delay a concurrent mutation during a stalled client write, subject to the existing 60-second socket timeout. Native window identity can change after a sample, so this does not qualify a real desktop run.

## Evidence

- `make verify` passed formatting, all-target compilation, strict Clippy and **283 tests passed, 5 intentionally ignored**. `git diff --check` passed. The new IPC fixture applies revoke and correction after a buffered provider result but before delivery; neither case emits a Delta. Existing fake-provider tests cover grounded authority checks during provider I/O, eligible derived recall, finalized-text voice parity and non-recirculation after revoke/reopen. The read-only P6 review found the original final-delivery race; a re-review found no remaining source blocker in that repaired path.
- A source-built daemon ran with a disposable agent home, SQLite store and local fake HTTP provider. It began with observation off, accepted normal text Ask, performed one low-priority tool-free maintenance call, projected its eligible derived task into a later normal Ask, persisted across daemon restart, and did not put a private marker into later provider inputs. The fixture counted six provider calls and one maintenance call. It used no native X11 capture or speech runtime.
- P2's bounded native transport, P3's fake event inbox and P4's scheduler have separate source fixtures. The daemon has no production native observation producer/worker. Consequently this run did not exercise one end-to-end screen event through native capture, model, commit and later recall. The safe recovery path after transport Settling, full interleaving of every correction/clear/delete-all/restart case, and fixture resource/latency measurements also lack an integrated direct proof. These are OPEN qualification items, not passes.

## Boundary

Source privacy repairs and the isolated text/maintenance path passed their focused checks. The P6 integrated acceptance remains PARTIAL. Production observation remains disabled. P7 may inventory the exact provider independently; P8/P9 cannot inherit a screen or installed-service pass from this receipt. No real screen, microphone, real-provider POST, owner database/service, deploy or push was used.

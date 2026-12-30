# Parallel provisional Mentor response — isolated qualification

Date: 2026-12-29. Branch: `codex/mentor-provisional`, created from current `main` at `d9225b0ce69177059f66f0003d910c38966716b4`. The separate `codex/mentor-teaching-docs` branch was not merged or used. This feature is **disabled by default** in `src/inference/provisional.rs` while the live latency and memory gates remain OPEN. No installed files, owner profile, project database, screen, microphone or physical speaker were used.

## Source behavior

For an admitted, selected-project desktop Ask with the configured model, the main Ask keeps the existing context, tool, permission, approval and commit path. The optional worker waits until that same turn owns the interactive reasoning lane, then checks the provider's exact loaded instance for at least two parallel slots. Its single no-tools request contains only the latest user text and trusted Mentor policy plus an evidence-free question instruction. It has an 80-token output cap and a ten-second deadline that includes capability discovery. A failed, late or non-question result cannot enter the answer or memory.

A serialized stream writer emits a separate `Provisional` or `ProvisionalUnavailable` event. Turn cancellation, project epoch and closed/final state are checked before event emission. The desktop shows a `Temporary thought` status outside the answer. Voice uses the existing separate acknowledgement speech ID (`turn_id - 1`) for either the generic cue or the provisional speech, never both. Answer text or final settlement stops that ID before answer speech. Generic acknowledgement remains the fallback. The main answer never waits for the worker and never sees its output.

The only runtime switch is `ENABLED = false`; there is no saved profile setting or installed exposure until qualification passes. When enabled for qualification, project text requests use the existing scoped stream to receive the temporary event; General and unselected-model paths keep their current behavior.

## Mock-provider evidence

Focused disposable fixtures passed with the model route simulated on loopback and project stores under a temporary directory. Both POSTs were held independently. The main POST arrived before an intentionally delayed 600 ms capacity response; the two provider requests overlapped. The provisional body had two messages, no tools and no General, other-project, current-project-memory or unseen-file marker. The main retained project tool schemas and excluded General, other-project and unseen-file markers. Only the completed main answer entered the selected project brain. A client-side stream fixture kept temporary status out of the canonical reply.

The provisional-first fixture produced a temporary event followed by the final answer. Final-first discarded a later provisional result. A main HTTP failure left no provisional answer in memory. Exact-turn cancellation discarded both late results. A one-slot model-list response prevented a provisional POST. The deadline fixture gave a slow provisional POST about 500 ms of a ten-second remaining budget; it timed out without retry. Simulated speech tests showed the final answer queue continuing within 150 ms after the provisional cancellation flag was set. These tests used no actual speech service or audio device.

| Fixture timing | First temporary event | Terminal main event |
| --- | ---: | ---: |
| Provisional first | 612 ms | 620 ms |
| Final first | none | 619 ms |
| Main failure after provisional | 612 ms | 614 ms |
| Exact-turn cancellation | none | 611 ms |

These times include a programmed 600 ms mock capacity delay. They are test scheduling observations, **not product latency** or a comparison to the existing path. The source records first provisional text, provisional audio-ready and main settlement timestamps for a later bounded measurement.

Checks: `cargo fmt --all`; `cargo test --offline provisional -- --test-threads=1` (11 passed); `cargo test --offline mentor_ -- --test-threads=1` (6 passed); existing project-brain text, delayed acknowledgement and bounded speech-queue focused tests passed; `cargo test --offline provider::tests:: -- --test-threads=1` (6 passed); `git diff --check` passed. A first default-profile test build hit ENOSPC before tests; only this new worktree's generated `target/` was removed. The reduced-debug build completed the listed tests. A full `make verify` remains OPEN because the root filesystem has very little free space.

## Live model evidence — OPEN

No live probe ran. At preflight, RAM available was about 3.4 GiB, the 8 GiB swapfile was full, and root free space ranged from 0.4 to 2.1 GiB during build recovery. These conditions are unsafe for two simultaneous requests to the loaded model. The exact loaded model, actual two-slot behavior, teaching quality, provisional text time, main-answer latency against the existing path, provider settlement after deadline and peak process/host memory are unmeasured. Qualify with the exact configured, already loaded instance and disposable text projects only after host headroom is safe. Do not load or substitute a model.

## Installed and audio evidence — OPEN

No installation, service restart, desktop UI, synthesis worker, playback, microphone or physical speaker was exercised. First provisional audio, actual interruption time, UI dismissal/restart behavior and installed project switching remain OPEN. Future audio timing may use a safe non-physical output fixture; physical speaker testing is outside this task. Keep the feature disabled until parallel capacity, isolation, cancellation, final-answer latency and memory gates all pass on the exact loaded model.

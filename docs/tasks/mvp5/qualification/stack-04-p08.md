# Stack 4 P8 — integrated source gate

Status: **Stack 4 source/fixture PASS; real-provider, native X11, physical voice, installed and live-latency gates OPEN**, 2026-12-26. Branch: `codex/mvp5-stack4-run`. P8 is a qualification and handoff boundary; it does not start Stack 5 or connect native/background work to the daemon.

## Accepted source boundaries

| Boundary | Accepted commit | Source result |
| --- | --- | --- |
| P1 interactive-first coordinator | `0cecdca` | PASS |
| P2 permissioned event admission | `3fe3971` | PASS |
| P3 separate storage consent | `5b7d111` | PASS |
| P4 versioned derived records | `052dd9f` | PASS |
| P5 owner controls | `8ef8e28` | PASS |
| P6 bounded observation worker | `535ee50` | PASS, fixture seam |
| P7 low-priority consolidation | `59b2a61` | PASS, fixture seam |
| P8 integrated source gate | This receipt's scoped commit, `MVP5 S4 P8: qualify background context source` | PASS, isolated fixture |

## Integrated isolated scenario

A disposable private SQLite store and local fake HTTP provider exercised a normal text A turn, a normal text B turn and a streamed Ask turn returning to A through the actual inference entry points. The fake provider checked the three request bodies; the third was streamed and included earlier A context. Topic selection returned both A IDs and excluded B from the selected snapshot. The snapshot was **511 serialized bytes** in this run. This tests the shared finalized-text path used by voice; no microphone, transcription or speaker ran.

For the same selected window and revision fixture under their respective policy epochs, observation off admitted **zero** queued work and no frame; private mode also admitted zero. With current capture and separate storage consent, one event was queued, a duplicate was coalesced, and one verified fake-image sequence produced a minimized uncertain observation. The provider saw one model-list request, two bounded synthetic-color image probes and one final image request. The final observation request had two messages and no action tools. The one-frame RAM slot was empty after completion; its source cap remains 4 MiB, and capture cadence is capped at one per second by P2. The integrated run's observation start-to-commit duration, an upper bound on frame age, was **12 ms**. It is not a native X11 receive-time bound. The SQLite main file contained no `data:image` text or PNG signature from this fixture.

The same engine then ran one tool-free consolidation request with an eligible A source. Correction and forget removed its dependent summary and the old source from recall and FTS. A working-context clear followed by consolidation of an older B source produced a row above the cutoff that remained outside implicit current context. Pause and revoke ended screen work. After reopening, the old observation required a fresh current grant and explicit owner-selected reuse edge before one more tool-free summary; model-proposed observation wording was not stored. Delete-all cleared documents, edges, indexes and consumed-source markers, and a second reopen found no recalled or inspectable records. The integrated fake provider recorded three summary requests with two messages and no tools; their serialized request sizes were **481, 478 and 500 bytes**. Logical SQLite document payload was **833 bytes** before delete-all, below the 16 MiB logical cap. These sizes do not include SQLite pages, journals or backups.

Fixture document identities were A `1/1`, B `2/1`, A return `3/1`, observation `4/1`, first summary `5/1`, owner correction `6/2`, pre-clear summary `7/1`, and selected-observation summary `8/1` (ID/revision). The first summary and correction were removed by source forget; all remaining rows were removed by delete-all. No private prompt text, screenshots or raw provider payloads are reproduced here.

## Qualification and limits

| Evidence tier | Result | Basis and next dependency |
| --- | --- | --- |
| Source/fixture | **PASS** | `cargo test stack4_integrated_isolated_source_lifecycle -- --nocapture`, `cargo test text_and_streamed_turns_share_restarted_context -- --nocapture`, and `cargo test activity_projection_returns_to_named_topic_without_unrelated_history -- --nocapture` each passed. `make verify` passed formatting, all-target compile, strict Clippy and **267 passed, 0 failed, 5 intentionally ignored** source tests. Independent read-only review found the initial A → B → A assertion insufficient; it was repaired to use actual Ask paths and exact selected IDs, and the reviewer found no remaining source blocker. Scoped staged diff and `git diff --check` passed before commit. |
| Real configured provider | **OPEN** | A fresh, bounded read-only loopback model-list query found the exact configured model ID absent. No real image POST, model load or substitution was attempted. Recheck exact identity before any synthetic real-image probe. |
| Native X11 and background scheduling | **OPEN** | The workers remain disconnected fixture seams. Native X11 reply deadline, allocation bound and ordinary selected-window usability are not qualified. No invisible client can authorize capture; native event subscription and daemon scheduling need separate work. |
| Physical voice and installed service | **OPEN** | The streamed Ask path was exercised with synthetic finalized text. No mic, speaker, installed executable, service restart or owner database was used. |
| Resource and live latency | **OPEN** | P7 measured one fake-provider interactive admission at 1 ms after release; the integrated source test measured queue depth 1, frame slot cleanup, request/payload sizes and a 12 ms observation upper bound. Idle/active product CPU and real Ask interference cannot be inferred from a parallel test runner with no daemon scheduler. Measure both under the same installed workload when authorized. |

P1–P8 source gates pass in this isolated worktree. Stack 5 remains a separate authorization and must start from these open provider, native transport, physical voice and installed dependencies. No owner `memory.db`, real display, microphone, model loading, service operation, deployment or network push was touched.

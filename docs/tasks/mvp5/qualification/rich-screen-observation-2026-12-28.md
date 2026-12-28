# Rich full-display observation and continuity — 2026-12-28

## Scope

The owner requested detailed activity collection before compaction and a bounded range of earlier observations in each new visual request. This change replaces the coarse activity picker for changed full-display samples with short application, focus, activity, visual-evidence and continuity fields. The model receives at most three structured observations from the last ten minutes of the same live screen grant, oldest first, labeled untrusted. A restart or changed grant does not automatically reuse older visual records.

Rust validates the model's exact five-field JSON proposal, normalizes a short slash topic separator, rejects URL and path-like forms, sensitive patterns, oversized values and vague fields, and stores only one bounded uncertain observation. The local provider accepted a strict JSON response schema. The full screen remains in each request; the encoder lowers resolution if the configured context budget cannot fit the first encoding. A later maintenance interval compacts two to eight current-grant observations per episode, with at most four short batches and source edges. Older coarse rows remain inspectable and are not promoted into episodes.

## Source checks

- `make verify`: formatting, all-target check, strict Clippy and 299 passed / 0 failed / 8 ignored.
- A fixture inserts four structured observations, verifies the oldest-first last-three window, excludes another grant, checks rollback on an arriving question, then verifies a sourced episode and consumed-source recall.
- A full-display worker fixture verifies that a prior observation reaches the model request and the next result records continuity. Image tests verify a 1920×1200 full display can be reduced to fit the 8K input estimate.
- The exact loaded `google/gemma-4-26b-a4b-qat` passed the two synthetic image-color probes. The local provider advertised two parallel slots and a 32K loaded context.

## Installed observation

- The owner enabled Screen monitor. The installed profile uses a 16K context budget for a clearer full-display image, within the loaded model's advertised 32K context. Memory remains enabled.
- A new live observation was saved at `2026-12-28T15:34:42Z` as document `#20`. Inspection showed a named application, a technical task focus, a qualified activity phrase and multiple visual cues, with `uncertain_visual` attribution. It is materially more detailed than the previous generic labels. No screenshot was written to the database or receipt.
- One private foreground Ask returned in 2.04 seconds while the monitor was enabled and idle. This is one sample, not paired latency or an interruption qualification.
- The display remained largely unchanged after the first current-grant record. A second live observation and a live episode from two current-grant sources were not observed in this run. Source fixtures cover the compaction transaction, not production quality.

## Follow-up: natural activity question and disk cleanup

- The installed desktop previously sent “what am i working on right now” through ordinary Ask, which reproduced `Malformed Gemma tool call`. The screen-intent check now recognizes that wording and two close present-tense forms when Screen monitor is checked. A past-tense memory question remains on the ordinary path. This route has a source test; a successful live desktop answer is still pending.
- Version `0.1.0-16b1b9b01579` was installed and both user services restarted. A separate ordinary text Ask succeeded against the loaded model after the restart. The exact activity question has not yet been retested through the desktop window because focus moved to another application during automated UI input.
- Sixteen inactive installed versions were removed after checking links, mounts and process references. The active version and one rollback version remain. Root free space rose from about 1.5 GiB to 6.6 GiB. No source tree, memory database or model assets were removed.

## Remaining gates

Retest the exact activity question through the installed desktop window. Observe at least two changing screens under one live grant, inspect the resulting episode and evidence edges, test foreground arrival during an active observation and maintenance call, and measure paired voice/text latency and resource impact. The model can still infer an action from a static screenshot; the prompt now asks it to qualify such inferences, and stored visual records remain explicitly uncertain. Do not promote this receipt to full MVP 5 acceptance.

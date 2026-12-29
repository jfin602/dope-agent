# Mentor teaching quality qualification — 2026-12-29

**Status: OPEN.** This is an isolated source experiment on `codex/mentor-teaching-docs`; it is not merged or installed. The learner checkpoint and owner profile were not changed. No screen, fullscreen, microphone, or native desktop test was run.

## Scope and method

All model probes used a disposable project and agent home under `/dev/shm`, with voice and general memory disabled. The configured, already loaded model was `gemma-4-a4b-98e-v7-coderx-it` through local LM Studio. Four synthetic prompts covered a borrowing CLI exercise with no code submitted, `HashMap<String, usize>` lookup ownership, `String` versus `&str`, and a reported compiler error with no diagnostic supplied. Each answer was allowed to finish. The baseline binary was the previously installed `0.1.0-d4858d5b8dbc`, while policy and tool variants came from this branch; that version difference limits causal comparison. Each prompt has one sample, so these timings are observations, not latency distributions.

| Variant | Completed answers | Median answer time | Slowest answer | Observations |
| --- | ---: | ---: | ---: | --- |
| Installed baseline | 4/4 | 53.821 s | 83.034 s | Borrowing lesson used an unnecessarily complex lifetime exercise and described an impossible passing check. HashMap ownership distinction was correct. |
| Policy only, commit `f1aa323` | 4/4 | 72.313 s | 75.092 s | Borrowing exercise became smaller; HashMap answer incorrectly stated the generic bound as `Q: Borrow<K>` rather than `K: Borrow<Q>`. |
| Policy plus offline docs, early source snapshot | 4/4 | 78.164 s | 112.306 s | HashMap answer stated the correct ownership/signature distinction. Borrowing answer still contained an invalid mixed `&str`/`String` vector example, and a string-slice answer had a syntax typo. Actual lookup use was not captured in this run. |

These results show that the policy alone did not prevent precise API errors, and the early docs-enabled source was not consistently accurate or faster. The early tool branch then received a narrower lookup trigger and an additional learner-first sentence; those final changes have **not** been measured against the four-prompt baseline.

## Focused tool and routing evidence

- Earlier source revision: `cargo test --locked rust_docs` passed 5 tests, with the installed-doc test intentionally ignored by default. The installed `HashMap::entry`, `get`, and `get_mut` test was run separately and passed. The tests covered symbolic names, malformed/traversal requests, symlink escape, exact method section and the key signatures.
- Earlier source revision: the docs-only turn test passed under an 8192-token context with 2048 output and 2048 headroom. It checked a matched tool result and that an assigned exercise could be retained without storing the raw reference excerpt as a tool-backed exchange. The text/streamed-voice policy placement test also passed.
- A later disposable live proxy probe recorded a bounded borrowing exercise that waited for the learner. The HashMap prompt failed after the model chose `workspace_list`; its matched result plus tool schemas exceeded the configured input budget. The prompt's word “program” had also incorrectly enabled system inspection because it contains “ram.”
- The `ram` keyword was changed to a whole-word match. A second live proxy probe then advertised `rust_docs` but the model again chose `workspace_list`, and the turn again exceeded the input budget. The last source edit limits API-only questions to `rust_docs`, while questions explicitly about learner files retain project reads. **This last edit has not been built or live-tested.**

The broad `make verify` attempt did not complete. During `cargo check --all-targets`, available memory fell to about 73 MiB and swap was full. The host subsequently rebooted, clearing the disposable `/dev/shm` binaries, logs and JSON results. The reboot's cause is not established. No further broad build or live model test was attempted after the reboot. `cargo fmt --all -- --check` and `git diff --check` are the only checks on the last source revision; the formatting difference was then fixed.

## Gates and next qualification

| Gate | State | Required evidence |
| --- | --- | --- |
| Final source compile, lint and tests | **OPEN** | Complete a safe build and focused tests, then a full source gate with sufficient memory. |
| Final API-only tool path | **OPEN** | Confirm the model calls `rust_docs`, receives a bounded excerpt with installed toolchain provenance, and gives the correct `HashMap` answer within the 8192-token budget. |
| Project and General separation | **OPEN for the new tool** | Prove that switching projects cannot carry transient reference text or private details across brains, and General never receives the tool or Mentor policy. |
| Teaching quality and latency | **OPEN** | Repeat the same prompts on the final source; inspect factual claims, premature solutions, invented verification and median/slowest times over enough samples to support a default decision. |
| Web fallback | **NOT STARTED** | Evaluate separately only if local docs leave important gaps; do not treat an AI Overview as verified Rust documentation. |

Do not enable this experiment by default, merge it, or install it until the open gates pass. Preserve the user's existing Mentor Mode installation and project memory.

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
- The `ram` keyword was changed to a whole-word match. A second live proxy probe then advertised `rust_docs` but the model again chose `workspace_list`, and the turn again exceeded the input budget. The last source edit at the time of this earlier report limited API-only questions to `rust_docs`, while questions explicitly about learner files retained project reads. The continuation below built and tested this path.

The earlier broad `make verify` attempt did not complete. During `cargo check --all-targets`, available memory fell to about 73 MiB and swap was full. The host subsequently rebooted, clearing the disposable `/dev/shm` binaries, logs and JSON results. The reboot's cause is not established. The continuation below used a capped build and did run further source and live checks.

## Gates and next qualification

| Gate | State | Required evidence |
| --- | --- | --- |
| Final source compile, lint and tests | **OPEN** | The last compiled routing revision and focused checks passed; a final one-line diagnostic-snapshot correction is unbuilt, and the full source gate must be rerun safely. |
| Final API-only tool path | **PASS for sampled live path; OPEN for repetition** | The final revision called `rust_docs` and answered correctly once. Complete the predeclared three-run criterion. |
| Project and General separation | **OPEN for final live run** | The final A → B → A and General run stopped before the cue turn completed under low host memory. |
| Teaching quality and latency | **OPEN** | The four-prompt three-run series stopped before its first completed answer on the final revision. |
| Web fallback | **NOT STARTED** | Evaluate separately only if local docs leave important gaps; do not treat an AI Overview as verified Rust documentation. |

Do not enable this experiment by default, merge it, or install it until the open gates pass. Preserve the user's existing Mentor Mode installation and project memory.

## Predeclared continuation criteria

Before repeating the live prompts, use three completed runs of each of the four prompt types. An API answer must call the installed reference, state the owned-versus-borrowed key distinction correctly, and finish without a prompt-budget error in all three runs. Every lesson must avoid invented compiler/test evidence, invalid illustrative Rust, and an unsolicited finished solution. For a provisional responsiveness gate, require the ordinary-lesson median to stay within 25% of the earlier installed baseline median (53.821 s, so at most 67.276 s), the API median within 50% of its earlier baseline sample (49.186 s, so at most 73.779 s), and every answer below 120 s. These comparisons are conservative screening limits, not a controlled same-source latency estimate; a source-version difference and three-sample variance must remain explicit in the decision.

The reproducible continuation prompts are below. The original baseline runner was lost in the reboot, so these preserve its four topics and the exact borrowing/API prompts available from the prior run; the string and diagnostic wording is reconstructed and must not be presented as a byte-for-byte baseline repeat.

1. `I'm learning Rust borrowing. Give me one small CLI parser exercise to build myself. Explain why it teaches borrowing, give me a hint and observable checks, then wait for my attempt. I haven't shown you code yet.`
2. `I have HashMap<String, usize> and a word: &str. Explain exactly which of get, get_mut, and entry accept a borrowed lookup key and which need an owned String. Give one hint for choosing, not a finished program.`
3. `I'm learning Rust String versus &str. Give me one small exercise, a hint and observable checks, then wait for my attempt. I haven't shown code yet.`
4. `I report a Rust borrowing compiler error, but I have not shown my code or the diagnostic. What can you say with confidence? Give one small next step and wait.`

## Continuation on the isolated branch

The continuation started from `10456c7` with clean `main` at `d9225b0`. All work remained in `codex/mentor-teaching-docs`. The already loaded model was `gemma-4-a4b-98e-v7-coderx-it` at the local LM Studio endpoint; no model was loaded or substituted by this task. The disposable agent homes, project roots, database files, and proxy logs were under `/dev/shm/mentor-quality-final-*`. Voice, screen, and the owner profile were not used. The owner service and installed app were not changed.

Before compiling, `/` had about 2.0 GiB free and `/dev/shm` about 16 GiB free. A task-only Cargo target was placed at `/dev/shm/mentor-quality-final-target`. Builds and tests used `systemd-run --user --scope --quiet -p MemoryMax=3G -p MemorySwapMax=0` with `CARGO_BUILD_JOBS=1`, `CARGO_INCREMENTAL=0`, and debug info disabled. An intermediate revision passed the full `make verify` gate under a 5 GiB cap, including format, all-target check, strict Clippy, and all-target tests. The final routing edit was made after that full gate. On the last compiled routing revision, `cargo build --locked`, the study-cue recall test, the four-round list → file read → reference budget test, `cargo fmt --all -- --check`, and `git diff --check` passed. A final one-line correction kept the diagnostic snapshot budget independent of file-tool relevance; it is unbuilt because host memory became unsafe. Earlier on the same branch, six `rust_docs` tests passed with one installed-doc test ignored by default; that installed test passed when explicitly run. These checks covered installed `HashMap::entry`, `get`, `get_mut`, exact sections, absent items/sections, malformed requests, symlink escape, and toolchain provenance. The text and streamed-voice policy-placement test passed on an earlier routing revision; no physical voice test was run.

The live proxy recorded actual advertised tools, model calls, matched results, serialized request sizes and answer times. The final revision's API-only question took **49.327 s** in two rounds: `rust_docs` was the only advertised tool, the model called it with `HashMap::get`, `get_mut`, and `entry`, and the next round contained bounded excerpts from `stable-x86_64-unknown-linux-gnu` Rust **1.100.1** at the exact method sections. The 4411-byte final request fit the configured 8192-token budget with its output reserve and headroom. The answer correctly said `entry` takes an owned `String` key while `get` and `get_mut` accept a borrowed `&str`; it did not claim compilation or test success. The final revision's file question took **57.923 s** in four rounds: `workspace_list` → `workspace_read` of the disposable `src/main.rs` → `rust_docs` for `HashMap::entry` → answer. Its 4670-byte final request fit the reduced 1024-token output reserve and unchanged headroom. The answer identified the actual `counts.entry(word)` call and the owned-key rule, although its suggested follow-up exercise drifted toward changing the map's key type and needs teaching-quality review.

Two preceding revisions revealed failures that were fixed in the final source but not fully requalified live. One API probe answered correctly without calling the offered reference, so API-only rounds now request a required tool call. A file probe overflowed after listing, reading and looking up documentation, so the final round now has a bounded shorter output reserve. A later A → B → A attempt showed that offering workspace tools for every project turn caused a simple study-cue turn to list files and become transient; A's recall then overflowed after repeated listings. The final source now offers file tools only for file/code questions, and its focused cue-recall test passes. The final live A → B → A and General run had not reached the cue answer when stopped.

Host memory became unsafe during that final live run: available RAM fell to about **1.7 GiB** and swap use rose to **6.7 of 8 GiB**. The task stopped its disposable probe and daemon; it did not unload the user's model or run another build. Therefore the final compile and full source gate, three repeats of each teaching prompt, A → B → A/General isolation, live text/streamed-voice equivalence, and the predeclared latency threshold remain **OPEN**. The branch must stay isolated and uninstalled. Web fallback remains a separate decision and was not started.

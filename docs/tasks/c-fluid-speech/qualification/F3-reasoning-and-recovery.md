# F3 — reasoning and recovery qualification

**Current disposition: PASS after explicitly authorized repair.** Source/mock, isolated commit-candidate and direct provider budget evidence passed. Earlier blocked/failed attempts below are historical and retained. The resulting SHA is recorded in the next receipt or orchestration progress after commit creation.

Disposition: **BLOCKED — required configured model is not loaded**, 2026-12-16. Provider budget qualification: **PARTIAL / unmeasured**. F5 stops at this prerequisite; no F3 implementation or commit, no F4 run.

Preceding passing boundaries:

- F1: `a215e590a96a9917b3b78524ceea1a417fe8ab61`.
- F2: `b69d4f5ec1e7836eb0c86c82b63a9117c48a5d80`, following explicitly authorized test repair. Working-tree verification: 157 passed, 0 failed, 5 ignored. Isolated task-only commit verification: 146 passed, 0 failed, 5 ignored. The original F2 failed attempts remain in its receipt and temporary evidence.

## Read-only preflight

Reviewed the configured output/context/reasoning selection, `src/config.rs`, request construction, `provider::complete_stream`, SSE `length` handling, context budget arithmetic and the existing ordered tool loop. The owner configuration was read only through a key allowlist; no unrelated configuration or secrets were recorded.

| Setting | Observed value |
| --- | --- |
| Model | `gemma-4-26b-a4b-qat` |
| Endpoint | `http://127.0.0.1:1234/v1/chat/completions` |
| Context / output / headroom | 8192 / 512 / 512 |
| Stream reasoning effort | `none` (explicit owner setting; unchanged) |

A read-only `GET http://127.0.0.1:1234/api/v0/models` returned HTTP 200 in **0.097 seconds**, with a five-second client timeout and 262144-byte response cap. The response contained 14 model entries:

- The sole loaded model was **`gemma-4-a4b-98e-v7-coderx-it`**, publisher ManniX-ITA, Q4_K_M, loaded context 45056.
- The corresponding Google model **`google/gemma-4-26b-a4b-qat`**, Q4_0, was explicitly **`not-loaded`**. The exact configured unprefixed ID was not listed. No alias equivalence or automatic fallback is assumed.

This is service/inventory evidence only. There were **zero generation requests**. Finish reason, generated token count, reasoning budget behavior and generation wall time are **not measured**. The inventory's tool-use capability is not evidence of a separate reasoning budget or successful reasoning-enabled completion.

## Stop and preservation

F5 requires an immediate stop for an unavailable required live model. A completion request might implicitly load a model or use a server fallback; neither was attempted. No model was loaded/reloaded/downloaded, no different model/provider was substituted, no owner service was restarted, and no installed config was changed. No audio device, native GUI or installed acceptance check ran. F3 source was left unchanged, so no F3 source gate or retry policy is claimed; F4 was not started. F1's original-question answer remains source-qualified local behavior, not live-model proof.

Evidence: `/tmp/dope-f5-bjbl61e9/resume/F3-config-settings.json` (allowlisted settings only) and `F3-model-inventory.json` (read-only server inventory). HEAD remains F2; index empty. Original owner edits remain uncommitted, original untracked files remain untouched, and the course stays at MVP 4.1.

Smallest next step: the owner makes the exact configured model available, or explicitly authorizes a configuration/model selection change. Then resume F3 with bounded direct reasoning-enabled probes, qualify the recovery policy and its source gate, and proceed to F4 only after F3 passes. No such change is authorized or performed by this receipt.


## Authorized loaded-model resume — 2026-12-16

The owner explicitly requested “use the loaded model instead, continue with the prompt”. The selected model for this isolated qualification is `gemma-4-a4b-98e-v7-coderx-it`. Installed configuration, its explicit `none` setting, services and model load state were not changed. Resumed HEAD: F2 `b69d4f5ec1e7836eb0c86c82b63a9117c48a5d80`. A fresh inventory confirmed this exact model alone loaded, Q4_K_M, loaded context 45056. All generation requests explicitly named it.

### Direct provider evidence

Three sequential, bounded, tool-free POSTs to `http://127.0.0.1:1234/v1/chat/completions`, each with a 120-second timeout and 262144-byte response cap. Temperature 0, non-streaming, no reasoning-effort override. The same privacy-safe question asked for the average speed of a train traveling 60 km at 30 km/h and another 60 km at 60 km/h. No private files, conversation, audio or tools were sent. Only final/provisional content, counts and metadata were retained; raw reasoning was discarded.

| Probe | Total output cap | Separate field | Finish | Prompt / generated / reasoning tokens | Wall seconds |
| --- | --- | --- | --- | --- | --- |
| Baseline | 512 | Absent | `length` | 62 / 512 / 367 | 35.928 |
| Separate-cap comparison | 512 | `reasoning_budget: 32` | `length` | 62 / 512 / 367 | 36.398 |
| Higher total cap | 1024 | Absent | `stop` | 62 / 598 / 367 | 43.725 |

The first two replies were identical incomplete answers, despite the candidate 32-token reasoning budget. This field did **not** enforce a separate budget on the selected endpoint/model. It was a capability probe, not an application parameter: the installed LM Studio 0.4.25+1 server bundle contains the `reasoning_budget` schema and mapping to `reasoning.budgetTokens`, and its SDK describes `reasoningBudget` for structured chat. These references do not establish OpenAI-route support. The [official endpoint documentation](https://lmstudio.ai/docs/developer/openai-compat/chat-completions) lists `max_tokens`; the measured production policy therefore sends only that total cap. This does not claim that every LM Studio API lacks separate budgets.

The 1024-cap reply completed with the correct **40 km/h**, calculated from 120 km divided by 3 hours. It retained reasoning, reported 367 reasoning tokens and used 598 total completion tokens. These are direct provider measurements; they do not yet prove the application retry loop, SSE, GUI, audio or installed acceptance. The intentional `length` probes were budget characterization, not failed application qualification gates.

Evidence directory: `/tmp/dope-f5-bjbl61e9/model-resume/`, containing fresh inventory, exact requests, sanitized results and the probe script. There were three generation calls, no automatic application retry and no later live call.

### Uncommitted F3 implementation attempt

- `src/inference/provider.rs`: typed output-limit classification for complete JSON and SSE; JSON now rejects an explicit `length` finish; request timeout accepts remaining turn time with a 120-second ceiling. Legacy JSON replies without a finish field remain accepted.
- `src/inference/stream.rs`: reject choice events after a terminal; classify `length` only after `[DONE]`. Original owner metadata/parser edits remain intact and unstaged.
- `src/inference/recovery.rs` (new): 1024-token recovery ceiling, full serialized-request/context/headroom check, 240-second total turn deadline, and at least 120 seconds remaining before retry.
- `src/inference/mod.rs`: at most one retry in the same ordered Ask, unchanged validated transient transcript, no retry after emitted deltas or open/write outcomes, cancellation checks around attempts, final-only output across the whole tool turn. The F2 persistence fixture now uses the ceiling so it continues testing an unrecovered `length` failure.
- `src/inference/recovery_tests.rs` (new): six fixture tests covering JSON/SSE recovery and second length, memory, read/inspect continuation, approval/write boundaries, emitted output/cancellation, late events/transport failure, and budget/deadline guards. They were authored but **not executed**.

### First failed source gate and stop

The initial format check found expected formatting differences in new edits; deliberate formatting completed. `cargo check --all-targets` then exited **101**:

```text
error[E0061]: this function takes 4 arguments but 3 arguments were supplied
src/inference/provider.rs:460
complete(&endpoint, &request_body, 0)
argument #4 of type std::time::Duration is missing

error[E0521]: borrowed data escapes outside of function
src/inference/provider.rs:24-25
is_output_limit: downcast_ref requires a 'static error object bound
```

These are mistakes in the new F3 attempt: one existing provider test caller was missed when adding the timeout argument, and the error-classification helper omitted the required object lifetime bound. Production and test targets fail compilation. No repair or retry followed this failed gate, in accordance with F5. Focused tests, Clippy, full verification and isolated commit-candidate checks were **not run**. No F3 PASS, safe commit boundary or application recovery claim is made. F4 remains NOT RUN.

The exact log is `F3-check.log`; failed sources and diff are retained in `failed-source/` and `failed-source.patch`. The smallest next repair is to update that test caller and the helper's error lifetime, then run the full F3 gate and separate commit-candidate checks before resuming F4.

### Preservation

All 27 original owner paths remain: 22 are byte-identical to the initial snapshot, and the original added/deleted lines are exactly preserved in all five shared files (desktop, inference, request, stream and Slint). `preservation.json` records the comparison. Index is empty; HEAD is still F2. No installed config/service changes, model loading/download, audio activation, native GUI check, push, checkpoint advancement or other stack work occurred. The only model substitution was the exact isolated selection explicitly authorized by the owner.


## Authorized repair and passing gate — 2026-12-16

The owner requested “diagnose, repair, continue”. The prior failed source and compiler output remain preserved. Starting HEAD was F2; exact status, HEAD and diff were captured in `/tmp/dope-f5-bjbl61e9/repair3/` before this repair. The two defects were corrected at their source: the error trait object now has the static bound required for downcasting, and the existing provider test passes the explicit 120-second timeout. No provider or tool-policy substitution was needed.

Checks on final working source:

- Format check and `cargo check --all-targets`: PASS.
- `cargo test --all-targets f3_`: **6 passed, 0 failed**. The six tests cover multiple JSON/SSE, success/failure, approval and cancellation cases, including preservation of complete read/inspect transcripts and absence of incomplete durable/history pairs.
- `make verify`: **163 passed, 0 failed, 5 ignored**, plus seven example targets with zero tests; includes all-target check and strict Clippy.
- Isolated F2 export with only task-owned F3 changes, `make verify`: **152 passed, 0 failed, 5 ignored**, seven empty example targets, format/check/strict Clippy PASS. All seven candidate source/document files were unchanged by formatting.
- Diff whitespace check: PASS. Original owner changes: 20 paths byte-identical and seven shared files with exactly the original added/deleted lines preserved. The original 27-path inventory remains intact.

The source gate qualifies one internal settled-length retry, no replay of executed read/inspect, no retry after open/write approval outcomes or emitted answer deltas, exact-turn cancellation and unchanged successful legacy JSON behavior. The previously measured direct provider evidence remains: the explicitly authorized model needed 598 output tokens for the train question; the 1024 allowance completed with reasoning enabled. A 32-token separate-budget field was ineffective and is absent from production requests. No new live probes were needed for this compile-only repair. Application-through-IPC live integration is deferred to F4.

Documentation changes in `docs/CONFIG.md` and `docs/VOICE.md` describe only the implemented 1024 ceiling, context rebudgeting, deadline and eligibility rules, with measured-model limits. Task commit contents: those two documents, inference/provider/stream, new recovery implementation/tests, this receipt and the orchestration record. No original owner hotkey, voice-prompt, schema-description or stream-metadata edits are included. The index staging procedure uses exact candidate blobs and explicit receipt paths, never whole-file staging of shared owner source.

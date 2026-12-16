# F4 — integrated response qualification

Disposition: **PASS — source/mock and isolated live-model gates**, 2026-12-16. Native GUI, audible TTS, physical microphone/speaker and installed acceptance are **NOT QUALIFIED**. F5 is complete after this boundary commit; no other stack or course milestone is started.

## Provenance

Starting orchestration HEAD: `be28b50d47b3a847b1526cb4387973b73793da50`. Original owner state and exact 27-path inventory remain in `orchestration-progress.md` and `/tmp/dope-f5-bjbl61e9/`.

Passing prior boundaries:

- F1: `a215e590a96a9917b3b78524ceea1a417fe8ab61`.
- F2: `b69d4f5ec1e7836eb0c86c82b63a9117c48a5d80`.
- F3: `49810540ba984ce6da4d8fd5aa06f8881069bf9f`, following explicitly authorized diagnosis/repair. The initial blocked/failed attempts remain in its committed receipt. Six focused tests passed; working verification 163 passed / 0 failed / 5 ignored; isolated commit candidate 152 / 0 / 5 ignored.

The isolated executable was built from the task-only candidate: all **42 tracked build inputs** under source/UI and Cargo/build files matched F3 HEAD Git blobs. Binary SHA-256: `45f68bfafa9793ebc9918be243ecac870af031b4d2486099fb1748652dd2b56b`. No owner source edits were compiled into this integration binary. It ran in new temporary profiles with private directories, mode-0600 config/socket, opt-in temporary memory, reasoning `default`, voice disabled, context/output/headroom 8192/512/512. No installed profile, socket or service was used.

Evidence directory: `/tmp/dope-f5-bjbl61e9/F4/`. It contains `qualify.py`, fixture/live JSON reports, daemon/build/check logs, separate profiles and the tested executable. Requests and final answers are privacy-safe fixtures. Raw reasoning was discarded; only character counts were retained. The local HTTP capture proxy forwarded the exact application request body and buffered the bounded provider response unchanged. This supports protocol/finish/completion evidence, **not** first-token or speech latency measurements.

## Source and scripted gates

| Check | Result |
| --- | --- |
| Focused IPC suite | 18 passed, 0 failed, 1 ignored |
| F4 `make verify` | 163 passed, 0 failed, 5 ignored; seven example targets with zero tests |
| Formatting / all-target compilation / strict Clippy | PASS |
| Task-only F3 candidate full verification | 152 passed, 0 failed, 5 ignored |
| Isolated scripted daemon | 14 IPC exchanges plus CLI capability check; 13 fixture provider calls; PASS |

The full suite includes F1 capability/selection/routing, F2 prompt acknowledgement, cue failure/completion/cancellation races, stale UI progress, F3 recovery, exact-turn lifecycle, approval mismatch/expiry, streaming IDs, stale replies/disconnect and memory tests. These are synthetic/source checks. No real synthesis, playback, microphone, native hotkey or desktop acceptance was exercised.

Scripted daemon outcomes:

- Original question through legacy text and streamed Ask: truthful completed local capability answer, **zero provider calls and zero action calls**. CLI repeated the same behavior.
- Explicitly selected fixture: exactly one read proposal and matched result; answer identified `ORCHID`. No arbitrary path access.
- Genuine `Open https://example.com` request: exact URL approval presented once and denied; canonical outcome reported denial. No browser/app launched.
- Selected temporary note: one exact approval and one write of `written once`; completed final answer. No second approval/action.
- Short question: completed answer `Four.` through legacy text; later streamed repeat also completed.
- Controlled `length` then `stop`: exactly two provider attempts in the same Ask, output caps 512 then 1024, final `Recovered once.`; one stored pair.
- Controlled second `length`: exactly two attempts, one explicit output-limit error, no stored incomplete pair.
- Cancellation: wrong turn ID returned `unknown`; exact active ID returned `cancel_requested`; late fixture result produced one error, no memory write; status became `settled`; the next turn completed.
- Every streamed response preserved its turn ID, consecutive event IDs and exactly one terminal completion/error. Default-reasoning turns emitted no provisional answer deltas. Eight completed pairs remained after the CLI check; no acknowledgement was sent to the provider or stored as a final answer.
- Same-user access succeeded as UID 1000 through a mode-0600 socket. Existing source checks cover peer credential enforcement; no cross-user live process was launched.

An initial **test setup rejection** is preserved as `setup-rejected-*`: the harness created the temporary `.config` parent with mode 0775, and the daemon correctly refused to start. There were zero IPC exchanges and zero provider calls. The harness was corrected to create a private parent and rerun in a fresh profile; no application code or permission check was weakened. This was a harness setup defect, not a failed accepted-request/model gate.

## Isolated live provider gate

The owner's explicit loaded-model selection remains `gemma-4-a4b-98e-v7-coderx-it`, Q4_K_M, loaded context 45056. Fresh read-only inventory verified the exact identity loaded before either call. Both requests used the existing LM Studio `http://127.0.0.1:1234/v1/chat/completions`, `stream: true`, `max_tokens: 512`, no tools and no `reasoning_effort` override. Sampling parameters were left at provider defaults. There was no model load/download, service restart or installed configuration change.

| Question | Finish | Provider / whole IPC seconds | Observed reasoning characters | Provider calls / retry |
| --- | --- | --- | --- | --- |
| Two plus two, one sentence | `stop` | 4.843 / 4.915 | 219 | 1 / no |
| Train: 60 km at 30 km/h, then 60 km at 60 km/h | `stop` | 34.656 / 34.746 | 744 | 1 / no |

Final answers:

- “Two plus two is four.”
- Train: **40 km/h**, with a completed explanation calculating 2 hours plus 1 hour, 120 km total, and 120 / 3 = 40 km/h.

Both application turns returned a single canonical completion and saved exactly one complete pair in their separate temporary databases. These SSE responses did not supply token usage; no token count is inferred from characters. F3's direct non-streaming probes separately reported 512/`length` and 598/`stop` with 367 reasoning tokens. F4 did **not** observe an automatic live retry: retry success and second-limit failure are qualified by scripted application/IPC fixtures, while successful reasoning-enabled generation is qualified live. Different prompt context and provider sampling mean F3/F4 are not identical deterministic runs.

## Original-question outcome and limits

The exact “Can you open files? What tools are available to you?” question completes locally from the trusted tool definitions. It describes read/inspect/open/write, selected-file limits and exact-action approval, states that no read file is selected, and says no tools or model request were used. This resolves the original irrelevant-open routing trigger without claiming unrestricted file access. **It is not live-model evidence.** The separate train question supplies the live reasoning-enabled completion evidence required by F4.

Evidence tiers:

| Tier | Disposition |
| --- | --- |
| Source/mock acknowledgement, progress, cancellation, tools, memory and recovery | PASS |
| Isolated committed-binary IPC/CLI integration | PASS |
| Selected live model, reasoning enabled, bounded completed answer | PASS |
| Automatic live retry | Not observed; only scripted recovery and separate direct budget probes |
| Native GUI/hotkey / audible TTS | NOT RUN |
| Physical microphone/speaker | NOT RUN |
| Approved real URL/app launch | NOT RUN; denial and approved temporary write qualified |
| Installed service/config acceptance | NOT RUN |

All qualification daemons exited, their owned sockets were removed, the capture listener was closed, and no process using the isolated executable remained. Temporary evidence and databases are retained. All 27 original owner paths remain: 20 byte-identical and seven shared files with exactly their original owner-added/deleted lines. No push, deployment, installed service restart/config edit, hardware activation, model download, checkpoint advancement or other stack occurred. P4/P7/C7 historical receipts are unchanged. The final F4 SHA is recorded in orchestration progress after commit creation, never inserted into this receipt.

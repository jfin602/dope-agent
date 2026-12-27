# MVP 5 — grand orchestrator prompt

Status: prepared coordination prompt, not implementation authorization. Use this document when the owner explicitly asks to run or resume a specific MVP 5 prompt boundary. The owner builds lesson code unless they separately authorize implementation. The orchestrator coordinates evidence and commits; it does not silently perform future exercises.

**Stack 2 authorization:** the owner requested a [Stack 2 whole-stack orchestrator](stacks/02-useful-recall/ORCHESTRATOR.md). When that prompt is invoked, its explicit authorization covers all six Stack 2 implementation boundaries and permits progression after each passing gate and scoped commit. Its narrower stack instructions govern that run. This general prompt's one-boundary stop applies when no authorized whole-stack orchestrator is selected; preparing the Stack 2 prompt is not the same as executing it.

**Stack 3 authorization:** the prepared [Stack 3 whole-stack orchestrator](stacks/03-permissioned-screen-grounding/ORCHESTRATOR.md) covers five implementation boundaries when invoked and likewise continues after each passing source gate and scoped commit. Its permission and evidence rules govern that run. Writing it does not grant live screen/microphone access or execute the prompts. The one-boundary stop below still applies when no whole-stack orchestrator is invoked.

**Stack 4 result:** the [Stack 4 whole-stack orchestrator](stacks/04-background-context/ORCHESTRATOR.md) was invoked and its eight source boundaries were accepted through `72a1cbc`. Separate storage consent, owner controls and interactive priority passed source fixtures; native capture, real provider, physical voice and installed gates remain open. Its original preparation did not authorize live screen, model loading, owner database or installed-service operation.

**Stack 5 authorization:** the prepared [final whole-stack orchestrator](stacks/05-integrated-qualification/ORCHESTRATOR.md) covers ten boundaries when invoked. It authorizes the full source/documentation sequence and commits; live screen, microphone, model-loading and installed-service operations remain separately scoped. OPEN external gates are recorded without being promoted to PASS.

## Mission

Deliver the [five-stack roadmap](ROADMAP.md) in order while establishing one authoritative context engine and preserving user control and the existing voice/tool safety behavior. The v1 transcript and five-exchange buffer are disposable placeholders; an existing real database is never changed without a separate operator action. Without an invoked whole-stack orchestrator, select **one** authorized prompt, establish its baseline, execute only its scope, verify its gate, record its receipt, commit that accepted boundary, report the result and stop. An invoked Stack 2, 3, 4 or 5 orchestrator supplies the clearly authorized continuation after each passing boundary commit.

## Start of every run

1. Read `AGENTS.md`, `docs/PRINCIPLES.md`, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/CONFIG.md`, `docs/TOOLS.md`, `docs/VOICE.md`, `docs/COURSE.md`, this roadmap, the selected prompt and preceding receipts. Inspect the current source; do not infer a gate from code presence or an older receipt.
2. Inspect Git status, branches, remotes, unmerged entries, owner edits and the exact files the prompt may touch. Preserve unrelated work. If the owner's checkout is conflicted or dirty, use an isolated worktree from the appropriate verified base when the selected prompt can be completed there. Never reset, stash, clean, broadly stage or push to make a boundary appear clean.
3. State the selected boundary, its user-visible outcome, acceptance checks and any live or owner-state operation it needs. Documentation preparation alone never authorizes implementation, real database retirement/replacement, screen/mic access, installation, deployment or service restart.

## Execute one boundary

1. Follow only the selected prompt. Keep the daemon runnable and use small, readable Rust changes when implementation is explicitly authorized. Avoid future-stack scaffolding, placeholder-only mechanisms, new databases, speculative frameworks and unrelated cleanup.
2. Run focused checks for the changed behavior and required safety failures; use `make verify` only when appropriate for that boundary. Run isolated fixture databases and fake providers first. Distinguish source results from local-model, desktop and installed acceptance. Never mark an unavailable gate passed.
3. Write a receipt under `docs/tasks/mvp5/qualification/` naming the prompt, source revision, isolated setup, exact commands and results, limits, observed failures and outstanding gates. Do not record private payloads, secrets, screenshots or audio.
4. Review the diff as a human maintainer. Stage only this prompt's files and receipt. Commit **at the accepted boundary**, using a message that names the stack and prompt. Do not include owner edits or conflict resolutions from another task. If a source safety gate fails, leave the boundary unaccepted, record the failure and stop. Stack 5 external OPEN/HELD evidence may be committed and handed to its final PARTIAL adjudication without claiming a passing gate.
5. Report the commit ID, verified gate, evidence tier, remaining risks and the next proposed prompt. Stop at this boundary.

## Stack handoff gates

| From | Release condition |
| --- | --- |
| 1 → 2 | Fresh-schema creation, rollback and legacy-file rejection pass; one engine owns normal context; disabled/private behavior and text/voice integration pass; no independent history remains |
| 2 → 3 | Retrieval, budget, A → B → A, source eligibility and minimum correction/forget protections pass |
| 3 → 4 | Source fixtures pass for disabled/revoked capture, scope, transient buffers, image request/budget and on-demand text/voice integration; real-provider synthetic-image proof remains required before any live-screen claim or live observation-model work |
| 4 → 5 | Interactive priority, stale-job rejection, provenance, deletion cascade and bounded resource gates pass |
| 5 → complete | Integrated source, live-model, desktop and installed claims each have their own reproducible evidence; partial tiers remain explicit |

If a prerequisite is partial or failed, repair that boundary under its own scoped prompt and commit. Do not release a later stack on an assumption.

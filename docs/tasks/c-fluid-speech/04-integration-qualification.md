# F4 — Integrated response qualification

Status: **WAITING — qualification prompt only**. Requires F1–F3 passing receipts. Read [stack rules](README.md), `AGENTS.md`, `docs/PRINCIPLES.md`, `docs/VOICE.md`, `docs/TOOLS.md`, preceding receipts, current source and git status. Run **only F4**, write `qualification/F4-integration-qualification.md`, then stop.

## Task

Verify the whole sequence: request admission → prompt temporary acknowledgement → real progress → bounded reasoning/tool work → exactly one completed final answer or explicit error. Include the original “Can you open files? What tools are available to you?” question, a genuine URL/app open request, an explicitly selected file read, a short simple question, a long reasoning case, and a failed `length`/retry case. Check voice and text paths, same-user IPC, approval/denial, cancellation, stale events, repeat turns and opt-in memory. Confirm a capability answer does not invent file access or claim a tool action happened. An acknowledgement must not appear as the final answer or in durable memory.

Run format check, `cargo check --all-targets`, focused suites and `make verify` after checking existing dirty work. Use scripted provider fixtures first. If the selected local model is already available, run bounded isolated-profile, read-only model checks without changing its installed service; capture request settings, finish reason, token usage when supplied, elapsed times, final answer, and whether a retry occurred. Record source/mock, live provider, native GUI, audible TTS, physical microphone/speaker and installed-service evidence as **separate** tiers. Do not use the owner's microphone/speakers or install/restart a service under this prompt. No test may claim every word was recognized or that speech sounded timely without real audio evidence.

## Gate

PASS requires source checks, a truthful completed answer to the original question, a successful bounded live-model answer on a reasoning-enabled question, and a clear `length` failure/recovery outcome without duplicated action. If F1 uses a trusted local capability answer, record that the original question did not exercise the model; do not call it live-model proof. If the model is unavailable or live checks fail, preserve the failure as PARTIAL/FAIL with the smallest next step; do not relabel mock success as live acceptance or change models automatically. Keep historical P4/P7/C7 receipts intact and do not advance the learner checkpoint.

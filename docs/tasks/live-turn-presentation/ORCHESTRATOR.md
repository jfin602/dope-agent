# Future execution prompt — live turn presentation

**Prepared only.** On an explicit request to run this orchestrator, execute [01](01-turn-shell.md) → [02](02-safe-activity.md) → [03](03-qualification.md) in order. Commit each accepted boundary separately. Do not advance the learner's MVP 4.1 checkpoint.

## Preflight

Read root and nested `AGENTS.md`, [PRINCIPLES.md](../../PRINCIPLES.md), [ROADMAP.md](../../ROADMAP.md), [ARCHITECTURE.md](../../ARCHITECTURE.md), [CHATS.md](../../CHATS.md), [MEMORY.md](../../MEMORY.md), [VOICE.md](../../VOICE.md), [TOOLS.md](../../TOOLS.md), [COURSE.md](../../COURSE.md), this README and all three prompts. Inspect the current stream, tool loop, Slint transcript, chat loader, Git status and prior receipts; re-check planned interfaces against source before editing. Preserve owner work. If the checkout is dirty, use an isolated worktree; do not reset, stash, clean or broadly stage.

An explicit whole-stack run authorizes source edits, disposable fixture homes, focused checks, receipts and scoped commits for these three boundaries. It does not authorize opening the real agent or project databases, real screen/microphone use, model loading or substitution, service restart, installation, deployment or network push. Use separate authorization for a live or installed tier.

## Boundary loop

For each prompt, require the preceding passing receipt, implement only that slice, run its positive and negative checks, and inspect the complete affected flow for a human maintainer. Keep one writer per shared file; read-only reviewers may check privacy, races or UI behavior in parallel. Do not display model reasoning, raw tool arguments/results, file contents, approval tokens or invented progress. Keep answer speech sourced only from final-answer text.

Write `qualification/01-turn-shell.md`, `qualification/02-safe-activity.md` or `qualification/03-integrated.md` after the corresponding gate. Each receipt records base/head, exact commands/results, positive and negative assertions, evidence tier, limitations and remaining OPEN items. Stage only owned files and that receipt, inspect the staged diff, run `git diff --cached --check`, then make the exact commit named in the prompt. Verify the new HEAD before starting the next prompt. Do not turn an unavailable native/live/installed tier into a source PASS.

Stop on a wrong-brain/chat/turn event, stale event shown after a switch, proposed tool labeled executed, secret or payload exposure, approval hidden by the disclosure, false Finished state, private detail surviving closure, answer speech from work events, or changed export bytes. A failed gate blocks dependent prompts; report the failure without weakening the check.

At closeout, report the three commits in order, actual checks and evidence tiers, remaining OPEN gates and worktree state. Update product-status prose only to the level verified by the receipts.

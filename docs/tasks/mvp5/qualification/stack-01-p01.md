# S1-P1 qualification — baseline and lifecycle contract

Status: PASS for the documentation boundary only. S1-P2 and every implementation, source, live-model, desktop and installed gate remain open.

## Scope and baseline

- Prompt: [S1-P1](../stacks/01-data-and-authority/01-baseline-and-lifecycle.md).
- Source revision: `6690ab68e5d6856f13b985419d298a95d39c7abf`; isolated worktree branch `codex/mvp5-s1-p1`.
- The owner checkout on `main` had unmerged and modified files. Work used an isolated worktree from the clean MVP 5 prompt-preparation revision; no owner changes were staged or resolved.
- During this boundary the owner clarified that v1 saved entries, IDs and five-exchange behavior are disposable. The resulting [contract](../stacks/01-data-and-authority/contract.md) and forward-looking docs use a fresh-store design. Historical MVP 3 source descriptions and receipts remain historical evidence.

## Review and observed results

| Check | Command or review | Result |
| --- | --- | --- |
| Baseline and owner state | `git status --short --branch`; `git rev-parse HEAD` in the isolated worktree | Clean detached worktree at `6690ab6` before edits; switched to `codex/mvp5-s1-p1`. Owner checkout left untouched. |
| Current lifecycle | `sed -n '1,245p' src/inference/mod.rs`; `sed -n '1,170p' src/context/agent_context.rs`; `sed -n '175,220p' src/config.rs`; `sed -n '330,485p' src/ipc.rs`; `sed -n '480,730p' src/ipc.rs` | Confirmed separate `MemoryStore`/`AgentContext` writes, ordered Ask/delete, stream cancellation check, save-before-history, session-only informational answers, startup restore and delete rebuild. |
| Voice entry and limits | `sed -n '740,870p' src/desktop/mod.rs`; `sed -n '1,105p' src/protocol.rs`; `rg -n 'TURN_LOCK|fn stream_ask|fn memory_delete' src/inference/mod.rs src/ipc.rs` | Finalized voice uses `AskStream` and the same inference path; raw speech state is separate. No exact-turn lease exists for nonstream Ask. |
| Forward contract consistency | `rg -n 'Migrate v1 without data loss|safe v1 migration|Transactional v1 migration|preserve v1 data|five-recent-exchange behavior' AGENTS.md README.md docs/CONTEXT.md docs/MEMORY.md docs/CONFIG.md docs/ARCHITECTURE.md docs/COURSE.md docs/ROADMAP.md docs/tasks/mvp5/ROADMAP.md docs/tasks/mvp5/GRAND-ORCHESTRATOR.md docs/tasks/mvp5/stacks/01-data-and-authority` | No remaining active preservation gate in those current contracts/prompts. The old eight-task drafts are explicitly marked superseded. |
| Formatting | `git diff --check` | Passed. |
| New document links | Local relative-link check on the contract, Stack 1 index, S1-P1/P2 prompts and this receipt | Five documents checked; no missing relative targets. |

The review accounts for every v1 field as historical-only, gives new IDs and provenance their own contract, distinguishes durable, informational, cancelled, disabled and private outcomes, and requires an existing legacy file to be rejected unchanged. The original user request, tool safety, cancellation and text/voice shared path remain requirements. No blocking design question remains for S1-P2; it must choose and test concrete new-schema size/retention limits.

## Evidence limit and next boundary

This is a source-reading and documentation review, not a compiler, migration, database, local-model or desktop test. No real `memory.db`, microphone, screen, service or installed binary was accessed. S1-P2 may implement the [fresh document schema](../stacks/01-data-and-authority/02-fresh-schema.md) only under its own authorization and must prove transactional creation, rollback, unsafe-path rejection and unchanged synthetic-v1 rejection. A real legacy-store retirement remains a separate operator decision.

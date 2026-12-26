# Stack 2 — whole-stack orchestrator prompt

Status: prepared, not executed. **Execution authorization:** the owner authorized this orchestrator to carry out the whole Stack 2 when invoked. A run of this prompt covers direct implementation of S2-P1 through S2-P6, focused tests, receipts and scoped commits at passing boundaries. Do not ask for a new implementation authorization between prompts. Writing this prompt does not itself start that run. This authorization does not include the owner's real database, live screen or microphone, service installation/restart, deployment, network push or later stacks.

## Mission and sequence

Read `AGENTS.md`, `docs/PRINCIPLES.md`, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/CONFIG.md`, `docs/TOOLS.md`, `docs/VOICE.md`, `docs/COURSE.md`, `docs/tasks/mvp5/ROADMAP.md`, the [Stack 1 contract](../01-data-and-authority/contract.md), all four Stack 1 receipts, this [Stack 2 index](README.md), and current source. The accepted Stack 1 base is `0f410a2`, but verify the actual branch and newer work before changing anything. V1 data/IDs are disposable under the owner-approved Stack 1 contract; existing version-5 documents are not.

Execute [P1](01-versioned-fts-foundation.md) → [P2](02-eligible-ranked-retrieval.md) → [P3](03-bounded-prompt-snapshots.md) → [P4](04-correction-lifecycle.md) → [P5](05-owner-controls-and-bounds.md) → [P6](06-living-activity-context.md) in order. **After each passing gate**, write that prompt's receipt, review the scoped diff, commit that boundary and continue to the next prompt in the same authorized run. Do not stop just to request permission between passing prompts. If a gate fails, repair within the current boundary and rerun focused checks. If it cannot pass safely, record the failure, leave later prompts untouched and stop. A partial gate does not release the next boundary.

## Ownership and subagents

Use one writer/owner for a boundary. Assign at least one bounded **read-only** subagent review of its main risk (schema migration, query safety, budget, correction, controls or routing), then collect findings before accepting the gate. Subagents may run read-only checks on the same revision. Do not have agents edit overlapping files or start the next prompt while another agent is changing the current boundary. The orchestrator owns integration, evidence and the commit decision.

## At every boundary

1. Inspect Git status, unmerged entries, worktrees and owner edits. Preserve unrelated work; use an isolated branch/worktree from the verified Stack 1 lineage when needed. Never reset, stash, clean, broadly stage, push or resolve unrelated conflicts.
2. State the current prompt's visible outcome and gate. Implement only its scope in straightforward, documented Rust; keep the daemon usable. The prompt may update relevant contracts when behavior changes, but must preserve historical receipts and the course checkpoint. Use existing rusqlite, IPC, inference and Slint paths; introduce no second authority, external vector DB, model-written fact, desktop capture or speculative framework.
3. Run focused fixture/fake-provider checks plus proportionate source verification. Distinguish source, live-model, desktop and installed evidence. Do not open the real `~/.config/dope-agent/memory.db`; schema tests use isolated version-5 fixtures. Do not hold a DB lock across model, tool, approval, capture or audio work.
4. Write `docs/tasks/mvp5/qualification/stack-02-p0N.md` with the base revision, exact commands/results, test data class, gate status, limitations and next dependency. Include no private prompt text, secrets, raw tool results or media. Check comments, names, docs and diff as a human maintainer.
5. Stage only this boundary's source, tests, directly relevant docs and receipt. Commit with the message specified by its prompt. Confirm the commit and clean scoped status before continuing. Never commit a failed or unverified completion claim.

## Hard gates and final handoff

- P1 must preserve every accepted version-5 document and rollback unchanged on failure; old v1 still fails closed. P2 may not begin with a broken or unvalidated FTS index.
- P2 must exclude ineligible evidence before ranking and at use. P3 may not inject untrusted recall as system instructions or omit the complete latest request.
- P4 must establish correction provenance and source/index invalidation. P5 must expose and protect owner controls **before** P6 builds any activity projection. No model-generated or automatic derived memory write is authorized in Stack 2.
- P6 uses a bounded on-demand projection from eligible source IDs. It must show A → B → A, ambiguous-topic uncertainty, private absence and correction/forget safety with exact fake-provider prompts. Only then mark Stack 2 source-qualified and propose Stack 3.

Do not turn source qualification into a live-model or installed claim. Stop the whole run if a required external operation or unresolved owner decision prevents the current gate; report the concrete blocker and retain the last accepted commit. Otherwise continue through all six prompts without another authorization request.

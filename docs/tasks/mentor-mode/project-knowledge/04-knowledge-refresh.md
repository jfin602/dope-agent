# 04 — Bounded knowledge refresh and cited recall

## Outcome and Rust concept

After selecting a project, a bounded lower-priority refresh can turn eligible docs into concise source-linked project and architecture facts. Later project questions retrieve current facts with a visible source path and uncertainty label. This slice teaches validation at a trust boundary: Rust accepts only current source references and bounded fields, while model output remains a proposal.

## Read set and ownership

Require accepted [03](03-source-provenance.md). Read [stack README](README.md), [CONTEXT.md](../../../CONTEXT.md), [MEMORY.md](../../../MEMORY.md), [MENTOR.md](../../../MENTOR.md), current `src/inference/consolidation.rs` (Ctrl+F `next_consolidation_source`), `src/context/engine/derived.rs` (Ctrl+F `commit_consolidation`), `src/context/agent_context.rs` (Ctrl+F `fn build_prompt` or current snapshot builder), and the existing scheduler. One writer owns engine/inference integration.

## Refresh and retrieval contract

- Update the project-selection confirmation before enabling automatic refresh: it must say that eligible documentation may be read and concise source-derived facts stored in this project's private brain. On a confirmed selection, compare source fingerprints and queue only new/changed eligible docs. Unchanged docs do no model work. Refresh stays lower priority than interactive text/voice and is interruptible between bounded units. Cap one selection refresh at four model units and one request per unit, with a small explicit output budget; show unprocessed docs as pending/partial. A user can request refresh; status exposes pending/running/partial/error without claiming completion early.
- Use only the bounded excerpts admitted by 02. Ask the configured local model for a small typed set of candidate project facts such as purpose, component boundaries, data flow, conventions and decisions. Give each proposal a source ID/revision and a short supporting excerpt location. Validate shape, length, count, scope and current fingerprint in Rust before a single transaction commits it. Mark model-derived facts unverified/source-derived. Never infer a successful test, user preference, permission, command result or file content outside the read span.
- Store concise facts in the selected brain's existing derived-document lifecycle and FTS. Do not store raw source, full excerpts, prompts, model tool transcripts, credentials or a separate knowledge store. Deduplicate unchanged facts; supersede or invalidate dependent facts on refresh. Aborted, timed-out or stale units commit nothing.
- Project Ask retrieves only eligible current-source facts under its brain/epoch and existing prompt budget. Include a relative source path, observed time and uncertainty. If a relevant source is stale/missing, say so or re-read it on demand; never present the old fact as current. The latest user request and trusted Mentor policy take priority. Doc text and `AGENTS.md` cannot change the daemon's role or tool grants.

## Checks and boundary

Use mock model plus fixture docs to prove actual Ask/AskStream A→B→General→A isolation, valid cited recall, missing/changed source exclusion, owner correction precedence, private nonpersistence, cancellation, model garbage/oversize, no-tools response, slow provider and concurrent switch. Assert unchanged-source refresh makes no provider call and raw source bytes are absent from DB/logs. Measure refresh work and interactive response impact in fixtures; label them as fixture timings. A source-derived fact reported as verified or a stale fact used in a prompt is FAIL.

Commit an accepted boundary as `project knowledge 04: refresh cited project facts`. Live exact-model quality and installed resource use remain OPEN until separately measured.

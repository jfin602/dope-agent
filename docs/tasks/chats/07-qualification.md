# 07 — Integrated chat and transcript qualification

## Outcome

Adjudicate whether chats, memory choice, privacy, retention, deletion and export work together through real entrypoints. Collect and label evidence tiers; this prompt adds no new feature beyond focused fixes.

## Read set and prerequisites

Require accepted [01](01-schema-and-migration.md) through [06](06-markdown-export.md) and their receipts. Re-read [CHATS.md](../../CHATS.md), [MEMORY.md](../../MEMORY.md), [CONTEXT.md](../../CONTEXT.md), [VOICE.md](../../VOICE.md), [PROJECTS.md](../../PROJECTS.md), [CONFIG.md](../../CONFIG.md), source and any nested instructions. Compare HEAD and schema version to earlier receipts before reusing evidence.

## Required matrix

- **Migration/restart:** known supported General/project schema fixtures, exact ID/content/edge continuity, Earlier conversation backfill, no recovery claim for previously pruned rows, rollback on injected failure, unknown/corrupt rejection, same-file reopen, disabled General `:memory:` behavior and project-reselection authorization.
- **Context:** actual text Ask, streamed Ask and finalized-voice entrypoints; active chat A→B→A; same-brain saved memory on/off; explicit one-request other-chat reference then absence; General/project A/project B isolation; latest-request and budget behavior; tool-backed exclusions; private multi-turn closure. Assert exact included and excluded IDs in fake-provider inputs, not just database contents.
- **Concurrency/privacy:** switch during stream, tool approval, cancel and uncertain settlement; stale client/worker rejection; chat delete/forget while maintenance is queued; no private data in disk, indexes, jobs, logs or export; no deleted fact or curated claim resurrected. A wrong-chat side effect or answer is FAIL.
- **Lifecycle/export:** archive, rename, search, clear, delete, bounded full-capacity behavior, completeness indicator, exact preview/save bytes, Markdown speaker/path/line compatibility and safe destination failures. Verify that deleting a chat cannot delete an already exported file and the UI explains this.
- **Native/live/installed:** source-built Slint controls with a disposable profile, exact configured loaded-model text quality and physical voice only when separately authorized, disposable package if available, owner-installed service/profile only with explicit authorization. Report source/mock, native, live, physical voice, disposable installed and owner-installed independently. Measure timing/resources only for an exercised tier and name its environment.

## Gate and closeout

Run focused tests and proportionate `make verify`; inspect formatting diffs before staging. A migration loss, cross-brain/raw-chat leak, private persistence, silent truncation, stale commit, dependent resurrection or unsafe export is FAIL and blocks closeout. Unavailable live/device/installed prerequisites are OPEN, not PASS. Write an integrated receipt with base/head, ordered commits, exact commands/results, tier matrix, known limits and remaining work. Update implementation-status statements in root README, AGENTS.md, [PRINCIPLES.md](../../PRINCIPLES.md), [ROADMAP.md](../../ROADMAP.md), [ARCHITECTURE.md](../../ARCHITECTURE.md), [CHATS.md](../../CHATS.md), [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md), [COURSE.md](../../COURSE.md), [PROJECTS.md](../../PROJECTS.md), [MENTOR.md](../../MENTOR.md), [VOICE.md](../../VOICE.md) and [TOOLS.md](../../TOOLS.md) only to the level actually verified. Preserve historical learner and qualification records.

Commit an accepted evidence boundary as `chats 07: qualify transcripts and context controls`.

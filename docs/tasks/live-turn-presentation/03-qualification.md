# 03 — Qualify the live turn presentation

## Outcome and boundary

Check the combined turn UI and activity stream through real entrypoints, fix only defects required by this slice, and reconcile product docs with observed status. Require accepted [01](01-turn-shell.md) and [02](02-safe-activity.md). Re-read [CHATS.md](../../CHATS.md), [VOICE.md](../../VOICE.md), [MEMORY.md](../../MEMORY.md), current source and both receipts.

## Required evidence

- **Source/fixture:** text and finalized voice turn identity, saved-turn reload, A→B→A and General/project isolation, hide/reopen, restart, private closure, bounded activity, approval access, denial, failure, cancellation and uncertain settlement. Assert work events never become saved context, export text or spoken answer.
- **Native Slint when available:** Working expands during the turn and Finished can reopen; timestamp and elapsed time are truthful; keyboard, selection, long Markdown, scroll-to-bottom, Mini/Extended, Pin/Sticky and voice controls remain usable. Use a disposable profile, not the owner's store.
- **Live/installed only when separately authorized:** exact loaded model, physical voice and owner-installed behavior are distinct tiers. Mark unavailable tiers OPEN; fixture timing is not product latency.

Run focused checks and proportionate `make verify`, inspecting any formatting changes. Stop on wrong-turn activity, leaked payload, hidden approval, false Finished, changed transcript/export bytes or private persistence. Write `qualification/03-integrated.md` with commits, commands/results, evidence tiers and remaining risks. Update README, AGENTS.md, [PRINCIPLES.md](../../PRINCIPLES.md), [ROADMAP.md](../../ROADMAP.md), [ARCHITECTURE.md](../../ARCHITECTURE.md), [CHATS.md](../../CHATS.md) and [COURSE.md](../../COURSE.md) only where their status claims changed. Commit an accepted boundary as `transcript 03: qualify live turn presentation`.

# Idle-aware resource suspension (proposed)

**Status:** Future backlog item, owner idea logged 2026-12-28. **Sequence:** Implement after project-selected Mentor Mode is complete; do not silently add it to the current MVP 5 or Mentor Mode work. No code or settings keys are implemented by this document.

## Motivation

An unattended Linux Mint computer can remain hot and sluggish when permissioned screen monitoring continues capturing frames and invoking local AI inference for hours without useful user activity. The persistent Dope Agent daemon must not imply persistent compute consumption. Keep the assistant available while allowing idle background work to sleep.

## Desired user experience

- Enable an **Automatically suspend background AI when idle** setting, on by default once this feature ships. The default inactivity timeout is **5 minutes (300 seconds)** and is adjustable in the Slint Settings view. Offer practical presets (for example 1, 5, 10, 15, 30 minutes) after validation.
- When the host user session has had no qualifying keyboard, pointer, or other OS-reported activity for the configured timeout, stop scheduling new screen captures and background vision-model analysis. Pause other discretionary background inference and memory-consolidation work, rather than continually computing while unattended.
- Automatically resume eligible monitoring when user activity resumes or the desktop session unlocks, respecting the user's existing observation permission and manual pause/revoke controls. Resuming must **not** bypass explicit consent or automatically reprocess the missed idle period.
- Keep the lightweight daemon, authenticated local IPC, UI activation, status, and interactive Ask/voice entry points available. Preserve existing memory, work in progress, and the selected project context.
- Distinguish **user inactivity** (no host interaction) from **agent work** (an explicitly requested task can continue even if its owner walks away). Idle suspension must not cancel an in-flight user-requested turn, approved tool operation, or project terminal job. Any automatic maintenance or observation work is lower priority and pauseable.
- Treat locked sessions and display sleep as strong idle signals where the OS can report them reliably; never treat the absence of a screen-content change or the selected project's file changes as proof of user presence.

## Proposed Rust lifecycle design

1. Use a small daemon-owned idle coordinator, with clear `Active`, `Idle` and `Suspended` states or an equivalent explicit transition model. The Rust policy layer—not model output—owns state, deadlines, permissions and cancellation.
2. Get idle duration and wake signals from the Linux Mint/Cinnamon/X11 session where feasible, with monotonic elapsed-time bookkeeping and bounded, event-driven checks. Research and test the actual X11/session interfaces before choosing dependencies; do not implement an expensive capture/polling loop to detect idleness.
3. Have background workers consult a shared suspension gate before scheduling capture/inference. On transition to suspended, cancel or safely finish eligible background work, discard buffered raw screen frames, and reject stale observation results at persistence/prompt-use boundaries. Do not interrupt user-owned jobs or hold SQLite transactions/locks across suspension.
4. On wake, recheck observation enablement, current grants, excluded apps, privacy state, model readiness and resource budgets before restarting capture. Never infer consent from activity alone.
5. Keep idle policy separate from persistent memory and from project selection. General and project brain databases remain physically isolated; idle events must not create a second context store or retain a raw activity log by default.
6. Future config names, validation ranges, daemon/desktop setting propagation and restart-vs-live-apply behavior will be defined during implementation in [CONFIG.md](CONFIG.md). No new `config.env` keys or UI controls exist yet.

## Qualification / acceptance criteria

- With observation enabled and no active user task, 5 minutes without user interaction suspends further screen capture, scheduled observation inference, and deferrable background compute. Verify CPU/GPU utilization and system responsiveness against an active-monitoring baseline on Mint/Cinnamon/X11.
- Returning through keyboard/pointer input or session unlock resumes allowed observation without a daemon restart and within an explicitly measured wake-latency budget. A manual pause or revoked grant continues to block capture after waking.
- A long-running explicitly requested task completes or retains its normal cancellation/approval semantics while the user is AFK; interactive Ask, Ping, desktop activation and push-to-talk remain reachable.
- No backlogged idle-period screenshots are replayed on wake; expired observations never enter memory. Existing SQLite data and per-project isolation survive sleep/wake and daemon restarts.
- Settings are saved and reloaded safely; disabled mode does not auto-suspend; the configured timeout is honored without excessive polling. Test repeated lock/unlock, rapid activity changes, capture failure, model busy/abort, and restart while idle.
- Record actual power/temperature/latency findings rather than claiming cooling or GPU savings solely from source tests.

## Scope boundary

This proposal is **not** general system suspend/hibernate, automatic shutdown of every model process, or a replacement for explicit observation permission. Whether to unload idle models after a much longer period is a separate measured performance decision because reloads can harm voice response speed. Primary goal: stop **unnecessary background processing** while preserving a fast, available assistant.

# Mentor Mode — implementation stack

Status: prepared specification and implementation prompts (2026-12-27). **No code has been implemented or tested by this documentation change.** See [Mentor Mode](../../MENTOR.md), [AGENTS.md](../../../AGENTS.md) and the active MVP 5 context plan.

Run one step at a time; commit independently and report actual tests. This feature is optional and must not expand normal-assistant permissions.

| Step | Deliverable |
| --- | --- |
| [01 — Workspace grants](01-workspace-grants.md) | User-selected root, typed scope/epoch, bounded scoped file reads and explicit revoke |
| [02 — Mentor experience](02-mentor-experience.md) | Teacher behavior, status in Slint/CLI, project-aware interactive voice/text |
| [03 — Terminal sandbox](03-terminal-sandbox.md) | Opt-in command execution actually confined by Linux sandbox, exact approvals, cancellation and failure-closed behavior |
| [04 — Learning memory and qualification](04-learning-memory-qualification.md) | Project-scoped learning records in sole SQLite engine when available, integrated permission and live acceptance gates |

**Order of safety:** no workspace-wide read without an explicit root grant; no command tool merely because `cwd` is set; no general terminal access without sandbox and explicit opt-in; no silent writes; no raw project file persistence just because the file is visible. Keep one local reasoning model and reuse the current agent loop and permissions. Keep the learner's hand-written course work independent from maintenance authorization. Do not treat an unexecuted prompt as an implemented feature.

# Project selection and Mentor Mode — ordered implementation plan

**Owner-updated 2026-12-27. Documentation on main only; no feature code implemented.** Read [PROJECTS.md](../../PROJECTS.md), [MENTOR.md](../../MENTOR.md), [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md) and root [AGENTS.md](../../../AGENTS.md). Project selection **implies** Mentor; there is no independent Mentor Mode toggle. Every project has its own SQLite DB. The current MVP 5 context engine is still planned: inspect implementation reality at each boundary.

| Task | Deliverable |
| --- | --- |
| [01 — Project registration and brains](01-project-registry-and-databases.md) | Stable project IDs, safe directory selection/creation, manifests, distinct private SQLite DBs, migration strategy |
| [02 — Project page and dynamic header](02-project-selector-ui.md) | Slint top-row Projects button, list/create/select/general navigation, active project title |
| [03 — Isolation and teaching](03-mentor-routing-and-memory.md) | Daemon-owned project routing, project-only history/context/FTS, bounded folder reads and teaching prompt |
| [04 — Workspace terminal](04-workspace-terminal.md) | Separate explicit terminal grant, OS-enforced workspace sandbox, diagnostic commands and approvals |
| [05 — Qualification and docs](05-integration-qualification.md) | A→B→general→A isolation, restart, screen/voice and native UI tests, performance and privacy receipts |

Do not insert Mentor functionality into normal assistant tools before security/selection gates. Each task must compile and preserve usable legacy behavior; where a task requires the MVP 5 context engine, either implement the required shared-engine substrate safely or declare the dependency, rather than building a second memory system. Never use \`cwd\` alone as a terminal sandbox. Run focused tests/format/Clippy, commit each boundary and report actual qualification separately. Do not retroactively advance the learner-authored Rust course checkpoint.

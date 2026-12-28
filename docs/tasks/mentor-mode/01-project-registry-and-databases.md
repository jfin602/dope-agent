# Task 01 — Project registry and physical SQLite brains

Read root AGENTS.md and docs/PROJECTS.md, docs/MENTOR.md, docs/CONTEXT.md, docs/MEMORY.md, docs/CONFIG.md and MVP 5 tasks 01–02; inspect actual source first.

Implement a typed, daemon-owned project registry under \`~/.config/dope-agent/projects/\`. Each project has a generated stable ID, user display name, canonical root path, a private metadata manifest and a **physically distinct** \`memory.db\` under its project-ID folder. The existing \`~/.config/dope-agent/memory.db\` remains the general brain. Do not store any memory text in project manifests or put project DBs inside repos. Reuse one versioned context schema/engine for each database, with safe v1 migration plans where applicable. Creating a project deliberately enables its project persistence independently of the general \`DOPE_MEMORY_ENABLED\` flag. Do not accidentally load general memory into a project.

Support registration using an existing folder or explicitly creating a new folder. Reject invalid names, duplicate canonical roots, unsafe roots, symlink substitutions, unwritable parents and unexpected existing project directories. Make creation consistent under failure (no false list entries or partially authorized project). Implement list, create, rename, remove registration, separately confirm destructive DB deletion, with private ownership/permissions and no source-folder deletion. A stable ID must survive rename/move by explicit re-link.

Use typed IPC, no model-generated project registration and no implicit grants. If the active engine is not yet safely multipliable across DB files and in-memory context, keep project selection disabled until Task 03 rather than providing a fake isolated brain.

Tests: two created projects yield two distinct DB paths/schema; no DB in source folder; no changes to general store; no cross-open; rename stable ID; duplicate root, traversal, symlink, malicious/corrupt schema, deletion, creation rollback and restart discovery. No real user data in tests. Commit and report verified results.

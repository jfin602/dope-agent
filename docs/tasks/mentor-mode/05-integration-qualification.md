# Task 05 — Integrated project and mentor qualification

Read all preceding tasks, root AGENTS.md and docs/PROJECTS.md. Inspect source again; do not assume earlier plans were implemented.

Exercise the physical SQLite layout and native app. Register two projects with different roots, verify unique database files and no project DB in a source tree, create A-only and B-only facts and a general-only fact, switch A→B→General→A through GUI and voice/text and capture exact prompts and memory inspector results. Verify project-created persistence when global persistence is disabled, private turns, restarts, missing/corrupt project DB handling, rename, safe removal (without deleting code), rejected symlink paths and clean revocation. Test in-flight streaming/tool approval/cancel/switch races. Header title must be correct, including long names, and Projects/Settings/Memory/Pin/Sticky all remain usable. Validate that selecting a project alone never starts microphone, screen capture or terminal commands.

Run live sandbox command tests and negative host-escape gates. Measure assistant and project switch latency, DB count/size, idle CPU/RAM and background impact. Keep source/mock, native GUI, live local model and installed systemd smoke test evidence separate. Do not mark installed gates passed from local source builds.

Reconcile AGENTS.md, docs/PROJECTS.md, docs/MENTOR.md, docs/MEMORY.md, docs/CONTEXT.md, docs/CONFIG.md, docs/TOOLS.md, docs/COURSE.md, docs/ARCHITECTURE.md, docs/ROADMAP.md, docs/PRINCIPLES.md and README with **what is actually implemented**. Run appropriate cargo fmt/check/clippy/tests or make verify; record outputs and failures accurately. Preserve original MVP 4 and MVP 5 qualification and course history.

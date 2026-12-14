# F1 — Capability routing and truthful answers

Status: **WAITING — implementation prompt only**. Read [stack rules](README.md), `AGENTS.md`, `docs/TOOLS.md`, `docs/VOICE.md`, current source and git status. Implement **only F1**, write `qualification/F1-capability-routing.md`, then stop. Do not start F2.

## Task

Fix the exact failure trigger. In `src/inference/mod.rs` (Ctrl+F `fn tool_relevance`), substring matching currently enables `open` when the user asks “Can you open files? What tools are available to you?”. In this product, `open` launches a website or installed app after approval; `read` requires a user-selected file grant. Make capability questions and “open files” questions receive a truthful answer without offering an irrelevant action tool. Preserve real launch requests (“open this website/app”) and ordinary inspect requests. Do not broaden file access, invent file browsing, or add a model-facing capability tool.

Use the current bounded tool definitions as the source of truth for the capability answer. Make the answer distinguish *possible* capabilities from tools enabled for this particular turn: selected-file `read`, limited `inspect`, approved URL/app `open`, and selected-destination approved `write`. If no file is selected, say so plainly. Choose the smallest maintainable path for a trusted capability answer; do not let model prose claim an action was performed. Keep CLI, desktop text, and voice Ask behavior coherent and one-Ask. Inspect `src/inference/request.rs` (Ctrl+F `build_with_tools`) and `src/context/agent_context.rs` (Ctrl+F `SYSTEM_PROMPT`) before choosing where the authoritative wording belongs.

## Gate

Add focused tests for the exact original question, “open files” without a selected path, a selected-file read, a real URL/app launch request, and ordinary system inspection. If the original question reaches the provider, verify its request does not advertise `open`; if a trusted local answer handles it, verify no provider request is made. Assert no unauthorized `read` occurs and any capability reply states grant and approval limits. Run format check, `cargo check --all-targets`, targeted tests, and `make verify` when safe. Report source/mock evidence only; do not claim the model now reliably finishes a reasoning-heavy request. Preserve unrelated dirty work.

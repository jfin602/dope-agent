# 02 — Wire `research_overview` into the Mentor model/tool/model loop

## Outcome

For an opted-in selected project, a model can ask one precise public-concept question, receive the helper's bounded overview and source links as a matched tool result, then write its own learner-first answer. General mode, private turns, background work and turns without online-research consent do not advertise or execute the tool.

## Read and dependency

Require a passing [01](01-source-and-browser-helper.md) with a permitted real source; a fixture-only helper is insufficient. Read root `AGENTS.md`, [TOOLS.md](../../../TOOLS.md), [CONFIG.md](../../../CONFIG.md), [MENTOR.md](../../../MENTOR.md), [MEMORY.md](../../../MEMORY.md), and actual source. Inspect `src/inference/request.rs` (Ctrl+F `build_with_tools`), `src/inference/mod.rs` (Ctrl+F `possible_tools`, `CheckedCall`, `run_agent_with_status`), `src/config.rs` (Ctrl+F `SettingsDraft`), and `ui/assistant.slint` (Ctrl+F `Settings`). Keep one writer for shared inference/config/UI paths.

## Implementation boundary

- Add one explicit default-off online-research setting and a clear Slint Settings disclosure that a model-authored public question goes to the named external source. The owner must turn it on; project selection, file-read grants and terminal opt-in do not imply network consent. Saving Settings must preserve the value. Enable the tool only while a selected project and the permitted helper are ready. No schema in General, private, background observation or maintenance requests.
- Add one `research_overview` function schema with a single `question` string. In Rust, reject empty or oversized questions (300 UTF-8 bytes maximum), code blocks, paths, URLs, account identifiers and obvious credentials before any browser launch. This is a guard, not proof that free text is public; document the residual risk in the consent copy. Do not send the full user prompt, workspace reads, project name, memory or diagnostics.
- Reuse the existing sequential tool loop: `possible_tools` for request budgeting, the actual enabled list on every round, `CheckedCall` preflight, the matched assistant call/result transcript, the current tool-round and 8192-byte result caps, and turn/brain/epoch cancellation. Preserve the required selected-file read before advertising optional research. Permit at most one research attempt per turn. A timeout, missing overview, challenge or source failure returns an explicit bounded status; it must not fabricate text or trigger a silent second provider. Do not let a late helper result enter a switched project or a cancelled answer.
- Keep the overview and links transient in the current turn. Source links may appear in the final answer when used, but the linked pages are not automatically verified. Maintain the existing completed user/final-answer persistence rule without creating a research database, raw-page record or automatic learning claim. Preserve learner-first teaching: one achievable exercise, useful hint, observable checks and no false claim of passed work.

## Acceptance and boundary

Through the real model request builder and tool loop, use a disposable project/profile and a local fixture helper to prove: off/General/private invisibility; exact schema and one-call limit; valid matched result then final answer; malformed/secret-bearing question denied before launch; no-overview/timeout/oversize handling; switch/revoke/cancel discarding stale results; no project A→B or General leakage; text and voice routing to the same selected brain. Test the `SettingsDraft` round trip. A mock provider proves wiring, not live-model behavior. Run focused Rust checks and review changed code for human readability; `make verify` only if appropriate, noting that it formats files. Update docs with source-only status and commit a passing boundary as `mentor research 02: wire bounded research tool`.

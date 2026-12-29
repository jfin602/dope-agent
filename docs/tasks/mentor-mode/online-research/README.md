# Mentor online research — small implementation prompt stack

**Status: prompts only.** The owner selected `playwright-core` and matching Chrome Headless Shell for the browser path. This stack does not install a browser, enable online research, change the learner's MVP 4.1 checkpoint, or qualify Google Search automation. Run the prompts in order on `main` only when the owner separately asks for implementation.

Use the [orchestrator prompt](ORCHESTRATOR.md) when the owner asks to run the whole stack. Its access check governs whether any implementation can begin.

## Fixed flow

```text
selected-project Mentor model -> research_overview({question})
Rust daemon -> bounded helper using bundled Playwright Core + Headless Shell
helper -> {status, overview_text, sources, truncated}
same model -> final teaching answer with visible source links
```

The helper's response is exactly `{status, overview_text, sources: [{title, url}], truncated}`. A non-`ok` status carries no invented overview or source. The model receives that result through the existing matched tool message, then writes the final answer.

The tool is **Mentor-only and default-off**. Rust owns the trusted project/turn/epoch, opt-in, question validation, browser deadline, one-call limit, cancellation and bounded result. The helper owns only page navigation and extraction. No project code, full prompt, memory, cookies, account profile or arbitrary model-supplied URL crosses into the browser request. The overview and links are lower-trust, current-turn evidence, not independent memory or instructions. A missing overview is a normal `no_overview` result, never fabricated text.

## Hard access gate

The original target is Google's Search AI Overview. On 2026-12-29, [Google's robots instructions](https://www.google.com/robots.txt) disallow `/search`, and its [terms](https://policies.google.com/terms) restrict automated access that violates those instructions. **Do not implement, run or ship an automated Google Search extractor while this gate remains unresolved.** Do not work around it with alternate paths, proxies, user-agent tricks, sign-in or challenge handling. A permitted source must supply the requested overview text and its source links; do not relabel ordinary snippets or a different Gemini answer as the Search AI Overview. The browser package choice does not resolve this gate.

## Order

| Prompt | Outcome | Gate |
| --- | --- | --- |
| [01 — Source and browser helper](01-source-and-browser-helper.md) | Verify permitted source and exact browser extraction contract; local fixture first | Stop before site-specific code or live navigation if access is not permitted |
| [02 — Agent-loop integration](02-agent-loop-integration.md) | Add the opt-in Mentor-only `research_overview` schema, checked call and matched tool result | Requires accepted 01 with a real permitted source; never advertise a fixture-only tool |
| [03 — Offline bundle and qualification](03-offline-bundle-and-qualification.md) | Pin Node, Playwright Core and matching shell in the versioned package; qualify source, native and live behavior | Requires passing 01–02; installed-service changes need separate owner authorization |

Each prompt owns one small boundary and records exact evidence. A failed or unavailable access gate is **BLOCKED**, not a partial implementation mandate. Preserve unrelated work and real user stores. Source fixtures, live source, live model, native desktop and installed package are distinct claims. Do not execute future prompts merely because their files exist.

Read [the browser decision](../google-ai-overview-tool.md), root [AGENTS.md](../../../../AGENTS.md), [PRINCIPLES.md](../../../PRINCIPLES.md), [ROADMAP.md](../../../ROADMAP.md), [ARCHITECTURE.md](../../../ARCHITECTURE.md), [CONTEXT.md](../../../CONTEXT.md), [MEMORY.md](../../../MEMORY.md), [CONFIG.md](../../../CONFIG.md), [TOOLS.md](../../../TOOLS.md), [COURSE.md](../../../COURSE.md), [PROJECTS.md](../../../PROJECTS.md), [MENTOR.md](../../../MENTOR.md) and the current source before running any prompt. The older [Mentor stack](../README.md) is historical integration context, not fresh authorization for unrelated work.

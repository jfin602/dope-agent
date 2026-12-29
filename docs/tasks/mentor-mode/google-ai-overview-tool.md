# Mentor online research tool — proposed plan

**Status: plan only.** This is a separate follow-up on `main`; it is not a passed Mentor lesson, an implemented tool, or permission to change the installed daemon. The learner's MVP 4.1 checkpoint stays intact.

## Goal and exact flow

When Mentor needs a precise public fact to teach a concept, the local model may ask one focused question. A small browser helper submits that question to **Google Search AI Overview** and waits. It returns only the overview text and the source links shown with it. The daemon gives that result to the same local model as a matched, temporary tool result; the model then writes its own answer to the learner.

```text
Mentor model -> research_overview({question})
daemon -> bounded browser helper -> Google Search AI Overview
helper -> {status, overview_text, sources, truncated}
daemon -> matched tool result -> same Mentor model -> final answer
```

This means the Search AI Overview visible in a Google results page. The Gemini web app and the Gemini API's Google Search grounding are different products. Neither is silently substituted for this browser flow.

## Smallest implementation boundary

1. **Feasibility gate first.** Check Google's current terms and machine-readable page instructions for this exact automated route before implementing or running the helper. Do not bypass blocks, challenges, sign-in requirements or rate limits. If this route is not permitted or cannot reliably expose the overview and its links, stop and report that result. Google's Search help says an overview appears only when its systems find one useful, so absence is an expected outcome.
2. Add one model-facing `research_overview` schema in `src/inference/request.rs`, advertised only for a selected project when the owner has enabled online research. Add one default-off setting through the existing `config.env` and Slint Settings paths; explain that it sends the focused question to Google. General mode, private turns, background observation and consolidation do not get the tool. The schema takes one `question` string. Existing four-round/eight-call and context limits still apply; additionally allow **one research call per turn**.
3. In `src/inference/mod.rs`, validate the question before any network request: one plain-text public-concept question, at most 300 UTF-8 bytes, with no file paths, code blocks, URLs, account identifiers or obvious secrets. Send no full user prompt, project code, memory, diagnostics or project name. Show the owner that enabling this feature sends questions to Google; keep it off by default. A validator cannot prove a free-text question contains no private detail, so that limitation must be visible in the opt-in.
4. Use one narrow, short-lived Puppeteer helper for the Google results page. It accepts only the validated question, uses an isolated browser profile, waits at most 15 seconds for the overview, extracts visible overview text and visible source title/URL pairs, then exits. It must not act as a general browsing, login, scraping or page-command tool. The daemon owns timeout, cancellation and cleanup; a project switch or disabled online-research setting discards any late result.
5. Return a bounded structured result: `status` (`ok`, `no_overview`, `timeout`, `unavailable` or `error`), `overview_text` (at most 4096 UTF-8 bytes), `sources` (at most four distinct HTTP(S) links with bounded titles/URLs), and `truncated`. Validate and escape extracted text/URLs; never return page HTML, scripts, cookies or profile data. On no overview, timeout or error, give the local model the status and let it answer with uncertainty. Do not invent an overview or silently substitute ordinary search snippets.
6. Keep question, overview and link list only in the current turn's matched tool transcript. They are lower-trust evidence, never system instructions or independent memory records. Existing completed user/final-answer persistence rules remain; a cited final answer can enter that selected project's memory, so later recall must still treat it as a past answer rather than fresh web evidence.

The one new dependency is the browser helper required by the chosen Puppeteer route. Rust still owns tool authorization, turn identity, result limits and persistence. This does not add a general Node service or a second memory store.

Implementation touchpoints for the later task: `src/inference/request.rs` (Ctrl+F `build_with_tools`), `src/inference/mod.rs` (Ctrl+F `possible_tools` and `CheckedCall`), `src/tools/mod.rs` (Ctrl+F `pub(crate) mod`), `src/config.rs` (Ctrl+F `DOPE_MEMORY_ENABLED`), and `ui/assistant.slint` (Ctrl+F `Settings`). Keep the helper's interface to one question in and one structured result out.

## Teaching behavior

- Call the tool only when a concrete, public factual question would improve the current explanation, such as a Rust language or standard-library detail. Do not make every lesson wait for online research.
- Treat the overview as a lead, not proof. Google warns that AI Overviews can make mistakes. Preserve the learner-first pattern: one small exercise, a hint, observable checks, then wait for the learner's attempt. Never claim source pages were read or tests passed from links alone.
- When the overview influenced the final answer, include the relevant links in a readable Sources line and identify the information as online research. If the result is absent or uncertain, say so briefly and continue from local knowledge or ask for the needed evidence.

## Acceptance checks before enabling in the installed app

| Check | Expected observation |
| --- | --- |
| One focused Rust question | One validated outbound question; overview text and up to four real source links returned as a matched tool result; local model answers without copying untrusted instructions. |
| No overview, slow page, changed layout, challenge or network loss | Bounded status within the deadline; no fabricated text or links; no hung Mentor turn. |
| Private/project data in proposed question | Rejected before browser launch. General/private/background turns never advertise the tool. |
| Project switch, cancellation or permission revoke while waiting | Helper stops or its result is discarded; no result enters another brain or a later turn. |
| Source link contains redirect, malformed URL or script text | Invalid links are removed; output is plain bounded data. |
| Teaching quality comparison | Repeat the earlier `HashMap::entry` borrowing scenario with and without research. Score factual correctness, learner-first behavior, source honesty, tool-call rate and added end-to-end latency. A citation alone is not a correctness pass. |

Use source fixtures for the parser/limits and a disposable profile for any permitted live browser test. Record source-test, browser, live-model and installed-service evidence separately. Do not touch the owner's actual project databases or restart the installed service during planning.

## Current external references

- [Google Search Help: AI Overviews](https://support.google.com/websearch/answer/14901683): conditional availability and possible mistakes.
- [Google Terms of Service](https://policies.google.com/terms): automated access must comply with machine-readable page instructions.
- [Gemini API: Grounding with Google Search](https://ai.google.dev/gemini-api/docs/google-search): a separate supported API that also returns text and citations; choosing it would be a separate design decision.

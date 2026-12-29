# Mentor online research tool — browserless plan

**Status: revised plan only.** This follow-up is on `main`; no research tool, provider account, API key or network request has been added. The learner's MVP 4.1 checkpoint stays intact.

## Answer to the browser dependency question

Yes. SerpApi documents a JSON endpoint for the **actual Google Search AI Overview**. It returns overview `text_blocks` and `references` with titles and links. Some searches return a short-lived `page_token` that needs one immediate second request. Dope Agent already has Rust `reqwest` and `serde_json`, so this route needs no Puppeteer, Playwright, Node or Chromium in the package. The current `reqwest` configuration has default TLS disabled; the later implementation must enable a TLS backend for HTTPS.

This is a **third-party hosted service**, not a free built-in Google endpoint. It needs a SerpApi account and API key, sends each research question to SerpApi, and is subject to its usage limits and current terms. An AI Overview may be absent. The provider choice and its data-handling terms must be accepted before implementation or live use.

Google's official Gemini API is also browserless and returns grounded answer text with citation links, but that answer is **not the Search AI Overview**. Its current Search-grounding terms require showing the grounded result with associated Search Suggestions and restrict modification or reuse. That is a poor fit for silently feeding the result to our local model for a rewritten lesson. Do not swap to that route without a separate review of the intended display and memory behavior.

## Exact proposed flow

```text
Mentor model -> research_overview({question})
daemon -> SerpApi Google Search JSON request
        -> optional immediate AI Overview token request
daemon -> {status, overview_text, sources, truncated}
same Mentor model -> final learner-first answer
```

The tool result contains only the overview text and its cited links, never ordinary result snippets disguised as an overview. The local model continues to own the teaching answer.

## Smallest implementation boundary

1. Confirm the owner's choice of this hosted provider, its current terms, available quota and data handling. Keep online research off by default and disclose where the question goes. Do not acquire an account, key or paid plan as part of the documentation task.
2. Add one model-facing `research_overview` schema in `src/inference/request.rs`, advertised only for a selected project when the owner has enabled online research. Add a default-off setting and API-key loading through the existing private `config.env`/Slint Settings path. General mode, private turns, background observation and consolidation do not get the tool. Allow at most one research call per turn within existing tool and context limits.
3. In `src/inference/mod.rs`, validate one public-concept question before network I/O: at most 300 UTF-8 bytes, with no code block, path, URL, account identifier or obvious secret. Send no full user prompt, project code, memory, diagnostics or project name. A validator cannot prove free text is public; the opt-in must disclose that limitation.
4. Enable TLS on the existing Rust HTTP client and use one fixed HTTPS SerpApi host, bounded response bytes and deadline, no redirects, and no key or query in logs. SerpApi documents the API key as a URL parameter, so never log full request URLs. Parse `ai_overview.text_blocks` and `ai_overview.references`; if only a `page_token` is present, make at most one immediate request to SerpApi's documented AI Overview endpoint. Never follow a model-supplied URL. Cancellation, project switch or disabling research discards late results.
5. Return `status` (`ok`, `no_overview`, `timeout`, `unavailable` or `error`), `overview_text` (at most 4096 UTF-8 bytes), `sources` (at most four distinct validated HTTP(S) title/URL pairs), and `truncated`. Return no page HTML, scripts, images, provider metadata or profile data. Absent overview or links are reported honestly; do not invent sources.
6. Keep the question, overview and links only in the current turn's matched tool transcript. They are lower-trust evidence, never system instructions or independent memory records. The existing completed user/final-answer persistence rules remain; a past cited answer is not fresh web evidence on recall.

No new browser runtime is planned. Enabling HTTPS adds the existing HTTP crate's TLS feature and its build dependencies; the hosted API, its key and network use are the larger tradeoff.

Implementation touchpoints for a later task: `src/inference/request.rs` (Ctrl+F `build_with_tools`), `src/inference/mod.rs` (Ctrl+F `possible_tools` and `CheckedCall`), `src/tools/mod.rs` (Ctrl+F `pub(crate) mod`), `src/config.rs` (Ctrl+F `DOPE_MEMORY_ENABLED`), and `ui/assistant.slint` (Ctrl+F `Settings`).

## Teaching behavior and acceptance

- Call research only when a precise public fact would improve the current lesson. Treat AI Overview text as a lead, not proof; linked source pages have not been read. Preserve one small exercise, a hint, observable checks, and a wait for the learner's attempt.
- When the overview influences the answer, show relevant source links and identify the result as online research. A missing overview, provider error or absent citation must not become a claimed fact.
- Test one real overview, no overview, token follow-up, expired token, timeout, malformed source URL, oversized result, cancellation and project switch. Compare the earlier `HashMap::entry` borrowing explanation with and without research for factual accuracy, teaching behavior, citation honesty and latency. A citation alone is not a correctness pass.
- Keep source fixtures, hosted-API, live-model and installed-service receipts separate. Use a disposable profile for any later live test; do not touch the owner's project databases or restart the installed service during planning.

## Current external references

- [SerpApi Google AI Overview JSON contract](https://serpapi.com/ai-overview) and [token follow-up endpoint](https://serpapi.com/google-ai-overview-api).
- [Reqwest TLS features](https://docs.rs/reqwest/latest/reqwest/tls/index.html) and [SerpApi key placement](https://serpapi.com/blog/fix-serpapi-errors-guide/).
- [Google Search Help: AI Overviews](https://support.google.com/websearch/answer/14901683): conditional availability and possible mistakes.
- [Gemini API Search grounding](https://ai.google.dev/gemini-api/docs/google-search) and [Gemini API terms](https://ai.google.dev/gemini-api/docs/terms): an official but different route with display and reuse restrictions.

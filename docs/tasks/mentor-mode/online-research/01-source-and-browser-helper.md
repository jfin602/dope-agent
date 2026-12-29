# 01 — Verify source access and build the narrow browser helper

## Outcome

Prove that one permitted page can supply overview text and source links through Playwright Core with the matching Chrome Headless Shell. The helper accepts one validated public-concept question and returns one bounded JSON result. It never acts as a general browser or follows a URL from the model.

## Preflight and stop condition

Read the [stack README](README.md), [browser decision](../google-ai-overview-tool.md), root `AGENTS.md` and the current helper/package patterns. Recheck the target site's current machine-readable instructions and terms before site-specific work or live navigation. Record the exact allowed route and evidence. If the target remains Google Search `/search` with the documented restriction, stop this prompt as **BLOCKED**. Do not implement selectors, launch a live Search page, or advance 02–03. A local HTML fixture may be used to evaluate Playwright mechanics, but it does not clear the access gate.

## Smallest helper when the route is permitted

- Pin one exact `playwright-core` version and its matching Linux x64 Chrome Headless Shell revision. Use a short Node script with one JSON request on stdin and one JSON response on stdout; reject malformed or oversized requests in the helper too. All diagnostics go to stderr without question text. No server, browser agent framework, persistent profile, extension, tracing, screenshot, download or runtime browser installation.
- Launch only the bundled executable in headless mode with a fresh temporary user-data directory. Use a fixed, reviewed origin and URL shape; encode the validated question as data. Reject redirects and final origins outside that scope. Do not inherit browser proxy/auth/session credentials or load owner cookies. Enforce one navigation, one extraction, an overall deadline, bounded page/result bytes and guaranteed process/profile cleanup on success, error or cancellation.
- Extract only the actual overview's visible plain text and its displayed source title/link pairs. Do not claim generic result snippets, generated answer text from another product, or an empty card as an AI Overview. Strip markup, normalize whitespace, cap text at 4096 UTF-8 bytes and sources at four distinct HTTP(S) URLs, and mark truncation. Return `ok`, `no_overview`, `timeout`, `unavailable` or `error`; never invent citations.
- Keep DOM selectors isolated and documented because page layout can change. Treat page text and links as untrusted data. Do not follow source links or retain HTML, screenshots, cookies or browser profile after the call.

## Acceptance and boundary

Use a local fixture page with overview, no overview, malformed links, oversized text and delayed response; assert exact structured outputs and cleanup. Then, only for a permitted target, run a separately authorized live check that confirms overview and links are actually present in the shell. Record versions, commands, results, access evidence and the selector's limits. No live pass from a fixture. Commit only a passing, permitted helper boundary as `mentor research 01: add bounded browser helper`; otherwise record BLOCKED without shipping a site-specific helper.

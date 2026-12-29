# Mentor online research tool — browser bundle decision

**Status: packaging decision only; Google Search automation blocked.** This follow-up is on `main`. No browser, Node runtime, research tool, installed-service change or live Google query has been added. The learner's MVP 4.1 checkpoint stays intact.

The [three-prompt implementation stack](online-research/README.md) covers the permitted-source gate, model-loop wiring and offline bundle. It is planning material, not implementation authorization.

## Decision for the smallest supported bundle

Choose **`playwright-core` plus Chrome Headless Shell**, both pinned to one Playwright release. Do not use `@playwright/test`, the full Playwright browser set, full Chrome, ChromeDriver or FFmpeg for this single-page text task. Although `puppeteer-core` itself is smaller, its npm package lists several runtime dependencies; `playwright-core` currently lists none, making the complete JS bundle simpler to pin and audit. Playwright documents `--only-shell` for headless-only Chromium installation. Bundle the matching shell and an exact Node runtime inside the versioned offline package, with no download on the owner's machine. Rust still owns tool permission, timeout, turn identity and the result contract.

A read-only size check on 2026-12-29 found:

| Component | Source version | Archive or package size | Meaning |
| --- | --- | ---: | --- |
| Matching Chrome Headless Shell for Linux x64 | Playwright 1.66.1 browser 161.0.8219.4 | 138,014,538 bytes (about 132 MiB) | Browser archive to bundle; installed size not measured |
| Full Chrome for Testing for Linux x64 | Same browser version | 218,035,902 bytes (about 208 MiB) | About 80 MB larger archive, excluded |
| Node Linux x64 LTS archive | 26.15.1 | 34,979,808 bytes (about 33 MiB) | Runtime archive; production bundle may contain only required files |
| `playwright-core` npm package | 1.66.1 | 14,151,675 bytes unpacked | JS library; package archive size not measured |

These are point-in-time source/archive measurements, not a built Dope Agent installer size. Playwright and browser revisions must be pinned together and the final archive, extracted disk use, Linux library closure and license notices measured before release. The current offline installer has a checked manifest and versioned payload; a future task would add the exact Node, JS and shell files there, with hashes and notices. No package manager or network access should be needed on the target computer.

## Google Search access gate

The intended page is Google Search's AI Overview under `google.com/search`. Google's current [robots file](https://www.google.com/robots.txt) says `Disallow: /search` for `User-agent: *`, and its [terms](https://policies.google.com/terms) restrict automated access that violates machine-readable instructions. That makes the proposed automated Search route unsuitable to ship as specified. Do not use browser flags, proxies, alternate URLs, sign-in tricks or challenge bypasses to evade the restriction. A browser also does not remove Google's own availability limits: an AI Overview appears only for some queries and may be inaccurate.

The package selection above is technically valid for a separately permitted browser task. **It does not authorize building or running the Google AI Overview scraper.** Before this Mentor tool can advance, identify a permitted source with the required text-and-links contract or obtain a clear authorized route. The rejected hosted-API approach is not silently restored.

## Conditional tool contract if access becomes permitted

```text
Mentor model -> research_overview({public concept question})
Rust daemon -> bounded Playwright Core helper -> permitted page
helper -> {status, overview_text, sources, truncated}
same local model -> learner-first final answer
```

Keep one research call per selected-project turn, explicit default-off online consent, a short deadline, bounded plain text and validated source links. Send no project code, private memory or full user prompt. Keep the result in the current turn's matched tool transcript; do not turn it into independent memory or trust page instructions as policy. On no overview, timeout, challenge, cancellation or project switch, return a clear failure rather than a fabricated answer. Verify teaching accuracy and added latency against the earlier `HashMap::entry` borrowing scenario before any installed acceptance claim.

Implementation touchpoints for a later authorized task: `src/inference/request.rs` (Ctrl+F `build_with_tools`), `src/inference/mod.rs` (Ctrl+F `possible_tools` and `CheckedCall`), `src/tools/mod.rs` (Ctrl+F `pub(crate) mod`), `src/config.rs` (Ctrl+F `DOPE_MEMORY_ENABLED`), `ui/assistant.slint` (Ctrl+F `Settings`), and `packaging/build.py` (Ctrl+F `MANIFEST`).

## Current references

- [Playwright browser installation and `--only-shell`](https://playwright.dev/docs/browsers), [Playwright 1.66.1 browser revision](https://github.com/microsoft/playwright/blob/v1.66.1/packages/playwright-core/browsers.json), and [Chrome Headless Shell](https://developer.chrome.com/docs/automation-and-testing/headless-chrome-shell).
- [Google robots instructions](https://www.google.com/robots.txt), [Google Terms of Service](https://policies.google.com/terms), and [AI Overview availability](https://support.google.com/websearch/answer/14901683).

# 03 — Bundle the browser and qualify the complete tool

## Outcome

One versioned offline Dope Agent package contains the exact Node runtime, `playwright-core` files and matching Chrome Headless Shell needed by 01–02. An opted-in selected-project model can complete the question → browser → matched result → teaching answer flow without package-manager access or downloads on the target machine.

## Read and dependency

Require passing [01](01-source-and-browser-helper.md) and [02](02-agent-loop-integration.md), including a permitted live source. Read root `AGENTS.md`, [browser decision](../google-ai-overview-tool.md), [CONFIG.md](../../../CONFIG.md), [TOOLS.md](../../../TOOLS.md), [MENTOR.md](../../../MENTOR.md), `packaging/build.py` (Ctrl+F `MANIFEST`), `packaging/install.sh` (Ctrl+F `verify_tree`) and the current release manifest. Do not treat a source-built helper or local browser cache as package proof.

## Packaging and checks

- Add only required Node, Playwright Core, helper and Headless Shell files to the existing checked, versioned payload. Pin exact versions, bytes, SHA-256 and source URLs; include license and third-party notices. Preserve executable modes for `node` and the shell, and validate the Linux shared-library closure on the intended Mint target. No npm, Playwright CLI, Chromium download or package-manager command on installation or first use.
- Keep browser paths rooted in the installed version, never the working directory, `$HOME` cache or a model-supplied path. Test missing/corrupt bundle, incompatible revision and unwritable temporary-profile failures as clear `unavailable` results. Measure final archive size, installed disk, warm/cold browser startup and total added turn latency; the earlier 132 MiB browser archive was only a preliminary download measurement.
- Build and install into a disposable home. Verify hashes, executable modes, rollback, no network during install, no owner profile mutation and cleanup after normal/error/cancel paths. Do not restart or replace the owner's installed service without separate authorization.
- With a permitted live source and an explicitly authorized disposable live-model session, compare Mentor teaching with research on and off for the earlier `HashMap::entry` borrowing mistake. Record the model's exact question, actual overview text/link presence, final explanation, citations, correctness and latency. A citation or one good answer alone is not a correctness pass. Also check a no-overview response. Keep source fixture, live source, live model, native UI and installed-service receipts separate.

## Documentation and commit

Reconcile README, [ROADMAP.md](../../../ROADMAP.md), [ARCHITECTURE.md](../../../ARCHITECTURE.md), [MEMORY.md](../../../MEMORY.md), [CONFIG.md](../../../CONFIG.md), [TOOLS.md](../../../TOOLS.md), [MENTOR.md](../../../MENTOR.md), [COURSE.md](../../../COURSE.md) and the browser decision with observed status. Record exact commands, versions, bytes, results and open gates. Commit only task-owned passing package/qualification work as `mentor research 03: bundle and qualify browser tool`. A missing permitted source, failed data boundary or unmeasured installed behavior stays BLOCKED or OPEN; do not label the tool shipped.

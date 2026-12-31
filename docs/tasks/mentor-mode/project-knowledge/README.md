# Project knowledge and ready diagnostics — follow-up implementation stack

**Status: 01–06 merged into source; curation follow-up open.** The owner authorized execution on 2026-12-30. Boundaries 01–05 implement ready diagnostics, bounded docs, versioned source provenance, cited unverified project-fact refresh and owner controls; each has a receipt under [qualification](qualification/). The [integrated receipt](qualification/06-integrated.md) separates passing source/local-sandbox and disposable native evidence from open loaded-model, physical-device and installed gates. The broader logical `PROJECT.md` and General `MEMORY.md` requirements remain [07 — Curated context](07-curated-context.md). The existing Mentor qualification remains partial; see [its latest closeout](../qualification/10-hands-off-closeout-2026-12-29.md).

The [Space Factory live test](LIVE-SPACE-FACTORY-TEST.md) is prepared for an already loaded exact local model and a disposable source-built profile. It has not been run.

The [original orchestrator](ORCHESTRATOR.md) records the authorization and ordered boundaries for 01–06. Those source changes build on the existing project registry, secure workspace reads, sandboxed diagnostics and one SQLite context engine per brain. They do not repeat or retroactively pass the original [Mentor 01–10 stack](../README.md), the learner's MVP 4.1 checkpoint, or open native/live gates. The [07 curated-context follow-up](07-curated-context.md) is not implemented by this merge.

## Owner-selected behavior

- Selecting a project confirms its canonical root and enables bounded project reads **and** Terminal Diagnostics in the same transition when the exact local sandbox preflight succeeds. There is no second enable approval. The confirmation names both capabilities. Each proposed Git/Cargo diagnostic still needs its own one-use exact-command approval. General mode never advertises diagnostics; revoke, project switch and daemon restart clear the RAM grant. If sandbox preflight fails, project selection remains usable and Terminal Diagnostics reports unavailable with the reason. A deliberate revoke stays off until an explicit enable or new confirmed selection.
- Project mode discovers a small set of available documentation paths under the confirmed root, including a root README and project guidance when present. The selection confirmation explains that eligible docs may produce concise, durable source-derived facts. The user can see the map and refresh state. A bounded, lower-priority refresh reads eligible docs and proposes project/architecture knowledge in **that project's existing memory.db**. Nothing is imported into General or another project.
- Documentation is lower-trust evidence. A model-created summary is labeled source-derived and unverified, with a relative path, source revision/content fingerprint and observation time. It cannot authorize tools, assert a passed test, become trusted instructions or silently replace an owner correction. Store no raw source files, secrets, full tool results or second document database. Changed, missing or re-linked sources make dependent knowledge stale before recall.
- Owner controls expose source, freshness, inspect, correct, forget and refresh. Private turns do not create knowledge. A failed/cancelled refresh commits no partial facts. The complete latest request and interactive priority remain intact.

## Ordered boundaries

| Prompt | Visible result | Primary owner |
| --- | --- | --- |
| [01 — Ready diagnostics](01-ready-diagnostics.md) | Selection reports diagnostics ready after sandbox preflight, with per-command approval unchanged | project selection, IPC, Projects UI |
| [02 — Documentation map](02-documentation-map.md) | Selected project shows bounded available docs and can safely read selected excerpts | workspace read, project docs catalog |
| [03 — Source provenance](03-source-provenance.md) | One project brain stores versioned source metadata and invalidates dependent facts on change | context engine and migration |
| [04 — Knowledge refresh and recall](04-knowledge-refresh.md) | Bounded source-derived facts become eligible, cited project recall | maintenance, inference and retrieval |
| [05 — Owner controls](05-owner-controls.md) | Docs/facts/freshness/refresh/correct/forget are visible for the selected project | IPC, CLI and Slint |
| [06 — Integrated qualification](06-qualification.md) | General/A/B, migration, sandbox, privacy, live and installed tiers adjudicated honestly | tests and receipts |
| [07 — Curated context](07-curated-context.md) | Planned logical `PROJECT.md` and `MEMORY.md`, idle upkeep and accuracy checks | not implemented by 01–06 |

Execute 01 → 02 → 03 → 04 → 05 → 06 with one source writer per boundary. 02 may use RAM-only metadata but must not invent a second memory authority; 03 owns every schema change before 04 writes source-backed facts. 05 can prepare UI in isolation, but its acceptance follows 04. Each prompt has focused checks, negative cases, a receipt and a scoped commit. Do not implement later boundaries to make an earlier one appear complete.

## Boundaries and exclusions

The documentation map starts from named entry points and bounded links under the selected root. It does not crawl the workspace, read generated/vendor/credential-like paths, follow symlinks or mounts, or silently ingest every Markdown file. Initial refresh limits are at most 12 files, 16 KiB per file and 64 KiB total source bytes, with explicit truncation. The executor may tighten these caps after measuring; raising them requires a documented reason and fresh negative tests.

No new database, embeddings service, vector index, autonomous source editing, shell, network research, screen permission or model substitution belongs to this stack. Approved diagnostics remain limited to the existing offline sandbox profiles. Doc refresh never runs a diagnostic. The actual local model, desktop, voice and installed service require their own evidence; source and fixture checks cannot stand in for them.

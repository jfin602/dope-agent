# Chats and exportable transcripts — implementation stack

**Status: 01–07 source/fixture boundaries completed in an isolated worktree and merged into `main`; integrated qualification remains PARTIAL overall.** The owner separately authorized execution of the [orchestrator](ORCHESTRATOR.md). See the [qualification receipts](qualification/) for each accepted boundary. This does not qualify the real profile, installed service, live model or physical voice. The historical learner checkpoint remains MVP 4.1.

The [live turn presentation plan](../../CHATS.md#live-turn-presentation--planned-not-implemented) and its [prepared stack](../live-turn-presentation/README.md) are a later, separate UI/stream slice. The completed 01–07 receipts did not implement or qualify a collapsible Working section, tool-activity feed or measured Finished row. Keep that boundary explicit when describing the source or planning its next exercises.

## Fixed contract

One daemon and one context-engine implementation serve General and physically separate project brains. A chat is a bounded conversation within one brain, not a project, model, permission grant or new database. Text and finalized voice use the active chat. New Chat starts without other chats' raw turns; same-brain saved knowledge is a visible per-chat choice; explicitly selected other-chat turns are one-request evidence. Private multi-turn chats are RAM-only. Completed eligible pairs form exportable transcripts; no raw audio, screenshots, tool results or automatically imported Idea Miner material. The [design contract](../../CHATS.md) governs details when a prompt is terse.

## Ordered boundaries

| Prompt | User-visible result | Primary owner |
| --- | --- | --- |
| [01 — Schema and legacy migration](01-schema-and-migration.md) | Existing eligible history appears as one Earlier conversation chat in a disposable store | context engine, schema, fixtures |
| [02 — Chat-scoped turn routing](02-turn-routing.md) | A new chat receives its own text and finalized voice turns without late writes after switching | brain router, IPC, coordinator |
| [03 — Prompt and memory selection](03-context-selection.md) | Fresh chat starts clean; saved memory and explicit other-chat reference behave predictably | retrieval, snapshots, budgets |
| [04 — Lifecycle, retention and private chats](04-lifecycle-and-retention.md) | Archive/delete/clear and private multi-turn chat have truthful retention and privacy behavior | engine, privacy, maintenance |
| [05 — CLI and Slint controls](05-owner-controls.md) | Users can create, switch, rename, search, archive, delete and inspect chats | typed IPC, CLI, Slint |
| [06 — Idea Miner Markdown export](06-markdown-export.md) | Preview and explicitly save selected eligible turns as source-citable Markdown | exporter, IPC, UI/CLI |
| [07 — Integrated qualification](07-qualification.md) | Complete source and available live/desktop/installed tiers are adjudicated separately | tests, receipts, doc status |

Run 01 → 07 in order, one writer per shared file boundary. A failed migration, cross-brain read, private persistence, stale chat write, dependent-record resurrection or unsafe export is a stop condition. Each accepted prompt needs focused positive and negative evidence, a scoped diff, a qualification receipt and a scoped commit. Do not use direct SQL setup alone to claim Ask-path context behavior. A partial safe slice may be committed only when its unfinished capability remains disabled or visibly unavailable; dependent prompts do not proceed from a failed gate.

## Decisions locked for this stack

- Preserve stable legacy exchange IDs and all surviving eligible content. Existing history goes into Earlier conversation; do not guess old chat boundaries or restore records already pruned.
- Chat metadata and membership live inside each brain's existing `memory.db`, or General's bounded `:memory:` when persistence is off. No per-chat files or transcript database.
- Keep the latest request intact and the one-model, interactive-first scheduler. Chat operations remain owner IPC, never model tools. No new async runtime, vector service, Pi integration or cloud fallback.
- Before exposing durable chat claims, replace silent oldest-first exchange pruning with bounded, visible per-brain retention. Reaching a limit must produce a truthful unsaved state, not silently shrink an older transcript.
- Chat deletion invalidates all dependent context and search paths before another turn; external exports are independent copies. A private chat cannot be exported.
- Exports use exact `## User` and `## Assistant` speaker headings accepted by Idea Miner's Markdown source adapter. Preview exact content and require an explicit user-chosen destination; do not import or run Idea Miner automatically.

## Evidence and scope

Source tests and fake-provider prompt captures use disposable homes and databases. Native Slint, exact loaded local model, physical microphone/speaker, disposable package and owner-installed service are distinct gates. The real `~/.config/dope-agent/memory.db`, real project brains, live screen/audio devices, service restart, model load/substitution, deployment and network push are outside this prepared stack unless separately and explicitly authorized at execution time. Do not rename historical checkpoints or mark a chat feature implemented from documentation alone.

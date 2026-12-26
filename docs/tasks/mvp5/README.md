# MVP 5 — context and memory prompt stacks

Status: architecture approved; Stack 1 is implemented and source-qualified in separate S1-P1 through P4 boundary receipts. Later stacks, live-model, desktop and installed qualification remain open. Historical learner exercises are not retroactively marked passed.

Start with the [five-stack roadmap](ROADMAP.md). Use the [grand orchestrator](GRAND-ORCHESTRATOR.md) to select, check, and close **one prompt boundary at a time**. [Stack 1 — data and authority](stacks/01-data-and-authority/README.md) is the only expanded stack so far. Later prompt preparation does not authorize its implementation.

The original eight task drafts below remain as historical design reference. Their v1 migration and five-exchange parity instructions are superseded by the accepted Stack 1 contract; do not execute the drafts as prompts. Later stacks will split their mixed scopes before implementation.

| Existing draft | New stack coverage |
| --- | --- |
| [01 — old schema/migration draft](01-document-schema-and-migration.md), [02 — old single-authority draft](02-single-authority.md) | Stack 1; superseded by its prompt boundaries |
| [03 — retrieval](03-index-and-retrieval.md), activity portion of [04 — working context and capture](04-working-context-and-capture.md), control portion of [07 — consolidation and controls](07-consolidation-and-controls.md) | Stack 2 |
| Permission and capture portion of [04](04-working-context-and-capture.md), [05 — multimodal provider](05-multimodal-provider.md) | Stack 3 |
| [06 — scheduler](06-background-scheduler.md), derived-memory portion of [07](07-consolidation-and-controls.md) | Stack 4 |
| [08 — integrated qualification](08-qualification.md) | Stack 5 |

The product contracts remain [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md), [TOOLS.md](../../TOOLS.md), [VOICE.md](../../VOICE.md), and [PRINCIPLES.md](../../PRINCIPLES.md). One SQLite engine owns normal memory and contextual state. Persistence stays opt-in at `~/.config/dope-agent/memory.db`; disabled mode uses SQLite `:memory:`. Private turns are isolated. Desktop observation remains off by default and separately permissioned. No prompt may silently introduce a second authority, raw media storage, autonomous actions, or a second reasoning-model instance.

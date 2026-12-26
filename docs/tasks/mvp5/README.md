# MVP 5 — context and memory prompt stacks

Status: architecture approved; the five-stack delivery plan and Stack 1 prompts are prepared. No MVP 5 implementation or qualification gate is claimed. The owner reports MVP 4 complete; reconcile older course and qualification wording against its receipts separately, without retroactively marking learner exercises passed.

Start with the [five-stack roadmap](ROADMAP.md). Use the [grand orchestrator](GRAND-ORCHESTRATOR.md) to select, check, and close **one prompt boundary at a time**. [Stack 1 — data and authority](stacks/01-data-and-authority/README.md) is the only expanded stack so far. Preparing these prompts does not authorize their implementation.

The original eight task drafts below remain as design reference. They are not an alternative execution order; later stacks will split their mixed scopes before implementation.

| Existing draft | New stack coverage |
| --- | --- |
| [01 — schema and migration](01-document-schema-and-migration.md), [02 — single authority](02-single-authority.md) | Stack 1 |
| [03 — retrieval](03-index-and-retrieval.md), activity portion of [04 — working context and capture](04-working-context-and-capture.md), control portion of [07 — consolidation and controls](07-consolidation-and-controls.md) | Stack 2 |
| Permission and capture portion of [04](04-working-context-and-capture.md), [05 — multimodal provider](05-multimodal-provider.md) | Stack 3 |
| [06 — scheduler](06-background-scheduler.md), derived-memory portion of [07](07-consolidation-and-controls.md) | Stack 4 |
| [08 — integrated qualification](08-qualification.md) | Stack 5 |

The product contracts remain [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md), [TOOLS.md](../../TOOLS.md), [VOICE.md](../../VOICE.md), and [PRINCIPLES.md](../../PRINCIPLES.md). One SQLite engine owns normal memory and contextual state. Persistence stays opt-in at `~/.config/dope-agent/memory.db`; disabled mode uses SQLite `:memory:`. Private turns are isolated. Desktop observation remains off by default and separately permissioned. No prompt may silently introduce a second authority, raw media storage, autonomous actions, or a second reasoning-model instance.

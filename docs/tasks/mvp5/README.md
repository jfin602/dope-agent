# MVP 5 — context and memory prompt stacks

Status: architecture approved; Stacks 1–2 are source-qualified in separate boundary receipts. Stack 3 prompts are prepared but not executed. Later stacks, live-model, desktop and installed qualification remain open. Historical learner exercises are not retroactively marked passed.

Start with the [five-stack roadmap](ROADMAP.md). [Stack 1 — data and authority](stacks/01-data-and-authority/README.md) and [Stack 2 — useful recall](stacks/02-useful-recall/README.md) are source-qualified. [Stack 3 — permissioned screen grounding](stacks/03-permissioned-screen-grounding/README.md) has five prepared prompts and a [whole-stack orchestrator](stacks/03-permissioned-screen-grounding/ORCHESTRATOR.md) that may advance across committed, passing source boundaries when invoked. The [grand orchestrator](GRAND-ORCHESTRATOR.md) remains the general coordination contract. Preparing prompts does not itself run them.

The original eight task drafts below remain as historical design reference. Their v1 migration and five-exchange parity instructions are superseded by the accepted Stack 1 contract; do not execute the drafts as prompts. Stack 2's prompts supersede the retrieval/activity/control portions; Stack 3's prompts supersede the permission/capture/multimodal portions. Later stacks will split their remaining mixed scopes before implementation.

| Existing draft | New stack coverage |
| --- | --- |
| [01 — old schema/migration draft](01-document-schema-and-migration.md), [02 — old single-authority draft](02-single-authority.md) | Stack 1; superseded by its prompt boundaries |
| [03 — retrieval](03-index-and-retrieval.md), activity portion of [04 — working context and capture](04-working-context-and-capture.md), control portion of [07 — consolidation and controls](07-consolidation-and-controls.md) | Stack 2 |
| Permission and capture portion of [04](04-working-context-and-capture.md), [05 — multimodal provider](05-multimodal-provider.md) | Stack 3 |
| [06 — scheduler](06-background-scheduler.md), derived-memory portion of [07](07-consolidation-and-controls.md) | Stack 4 |
| [08 — integrated qualification](08-qualification.md) | Stack 5 |

The product contracts remain [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md), [TOOLS.md](../../TOOLS.md), [VOICE.md](../../VOICE.md), and [PRINCIPLES.md](../../PRINCIPLES.md). One SQLite engine owns normal memory and contextual state. Persistence stays opt-in at `~/.config/dope-agent/memory.db`; disabled mode uses SQLite `:memory:`. Private turns are isolated. Desktop observation remains off by default and separately permissioned. No prompt may silently introduce a second authority, raw media storage, autonomous actions, or a second reasoning-model instance.

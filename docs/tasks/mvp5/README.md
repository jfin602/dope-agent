# MVP 5 — context and memory prompt stacks

Status: architecture approved; Stacks 1–3 are source-qualified in separate boundary receipts. Stack 4 P1–P8 are source-qualified in boundary receipts. P6 observation and P7 consolidation are fixture-only and disconnected from native capture or daemon scheduling. The final Stack 5 prompts are prepared; live-model, desktop and installed qualification remain open. Historical learner exercises are not retroactively marked passed.

Start with the [five-stack roadmap](ROADMAP.md). [Stack 1](stacks/01-data-and-authority/README.md), [Stack 2](stacks/02-useful-recall/README.md) and [Stack 3](stacks/03-permissioned-screen-grounding/README.md) are source-qualified. [Stack 4 — background context](stacks/04-background-context/README.md) has eight prompts, with P1–P8 source-qualified, and a [whole-stack orchestrator](stacks/04-background-context/ORCHESTRATOR.md) that may advance across committed, passing source boundaries when invoked. The [final Stack 5 prompt stack](stacks/05-integrated-qualification/README.md) and [whole-stack orchestrator](stacks/05-integrated-qualification/ORCHESTRATOR.md) address the remaining source-to-live gates. The [grand orchestrator](GRAND-ORCHESTRATOR.md) remains the general coordination contract. Preparing prompts does not itself run them.

The original eight task drafts below remain as historical design reference. Their v1 migration and five-exchange parity instructions are superseded by the accepted Stack 1 contract; do not execute the drafts as prompts. Stacks 2–4 supersede their retrieval, capture, scheduler and derived-memory portions. Stack 5 splits the remaining integrated qualification scope into ten prepared boundaries; preparation is not execution.

| Existing draft | New stack coverage |
| --- | --- |
| [01 — old schema/migration draft](01-document-schema-and-migration.md), [02 — old single-authority draft](02-single-authority.md) | Stack 1; superseded by its prompt boundaries |
| [03 — retrieval](03-index-and-retrieval.md), activity portion of [04 — working context and capture](04-working-context-and-capture.md), control portion of [07 — consolidation and controls](07-consolidation-and-controls.md) | Stack 2 |
| Permission and capture portion of [04](04-working-context-and-capture.md), [05 — multimodal provider](05-multimodal-provider.md) | Stack 3 |
| [06 — scheduler](06-background-scheduler.md), derived-memory portion of [07](07-consolidation-and-controls.md) | Stack 4 |
| [08 — integrated qualification](08-qualification.md) | Stack 5 |

The product contracts remain [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md), [TOOLS.md](../../TOOLS.md), [VOICE.md](../../VOICE.md), and [PRINCIPLES.md](../../PRINCIPLES.md). One SQLite engine owns normal memory and contextual state. Persistence stays opt-in at `~/.config/dope-agent/memory.db`; disabled mode uses SQLite `:memory:`. Private turns are isolated. Desktop observation remains off by default and separately permissioned. No prompt may silently introduce a second authority, raw media storage, autonomous actions, or a second reasoning-model instance.

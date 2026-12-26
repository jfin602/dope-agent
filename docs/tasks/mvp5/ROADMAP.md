# MVP 5 — five-stack delivery roadmap

Status: planning and Stack 1 prompt preparation only. This roadmap organizes the owner-approved [context](../../CONTEXT.md) and [memory](../../MEMORY.md) contracts; it does not mark implementation complete or authorize a prompt run. Execute one bounded prompt at a time through the [grand orchestrator](GRAND-ORCHESTRATOR.md), with a recorded gate and a scoped commit at each accepted boundary.

| Order | Stack and user-visible result | Planned prompt boundaries | Gate before the next stack |
| --- | --- | --- | --- |
| 1 | [Data and authority](stacks/01-data-and-authority/README.md): recent text and voice context survives through one engine without losing v1 memory | Baseline and lifecycle contract; document schema and migration; one engine cutover; private mode and parity | Exact v1 IDs, timestamps, full text and tool markers survive; migration rollback and unsafe-path rejection; enabled/disabled parity; no independently mutable `AgentContext`; private absence |
| 2 | Useful recall: relevant older evidence returns without a chat selector | Relational/FTS5 indexes; deterministic eligibility and ranking; bounded prompt snapshots; activity/topic return and minimum inspect/correct/forget controls | Old relevant fact and A → B → A fixtures pass; latest request intact; deleted, corrected, expired, private and unauthorized evidence absent |
| 3 | Permissioned screen grounding: the user can ask about a fresh, approved screen scope | Consent/status/scope/revocation; bounded transient X11 capture; verified local multimodal request; opted-in text/voice scenarios | Observation disabled means no capture; revoke and scope changes invalidate pending work; no raw frame on disk; synthetic-image proof before live screen claims |
| 4 | Background context: useful observations and summaries without slowing conversation | One prioritized coordinator; coalesced event work; validated provenance-bearing interpretations; bounded consolidation and full retention/controls | Interactive requests win; stale jobs cannot commit; forget invalidates derived records and indexes; resource and latency impact measured |
| 5 | Integrated qualification: reproducible evidence for real usefulness and privacy | Cross-stack fixtures; local-model and desktop tasks; installed/restart and resource qualification | Source, fake-provider, live-model, desktop, and installed results are distinguished; failed gates remain open |

## Boundary rules

- Finish and review one prompt before starting the next. Each prompt specifies a narrow deliverable, exclusions, observable acceptance, a receipt, and a commit boundary. A failed migration, privacy, deletion or permission check stops progression.
- Preserve the one authoritative SQLite hybrid document-relational engine. An immutable prompt snapshot, bounded RAM frame buffer, transient tool messages or rebuildable FTS index is not a second memory authority. Use the existing synchronous Rust, IPC, configuration, tool and voice paths until a measured feature need justifies a new mechanism.
- Keep storage and observation independent: `DOPE_MEMORY_ENABLED=false` creates and hydrates no persistent database; observation starts off; permission to capture does not grant permission to persist an interpretation. Isolated private turns cannot feed normal retrieval, jobs or logs. Never retain raw screenshots or audio by default.
- Preserve v1 data, stable list/delete IDs, the five-recent-exchange behavior until its replacement is verified, the complete latest request, tool-backed history exclusions, exact-action approvals and cancellation semantics. Do not hold a database lock across model I/O, capture, audio or approval waits.
- Use isolated fixtures and source-built processes for early gates. Do not migrate the owner's real database, inspect a live screen, operate microphone/speakers, install or restart a service from a prompt that lacks the corresponding authorization. Report unavailable native/live evidence as open, not passed.

## Architecture questions to settle in Stack 1

The current source stores successful pairs in `MemoryStore` and separately appends bounded history to `AgentContext`. The first contract prompt must trace the exact Ask, cancellation, save, restore and deletion order and decide how **session-only informational turns** remain available without being mislabeled as durable successful exchanges or becoming another independent history. It must also specify how legacy integer IDs remain stable among new document kinds, how private turns are isolated, and how failed migration leaves v1 untouched. These decisions are reviewed before schema implementation.

## Planned handoffs

Stack 2 consumes Stack 1's stable document envelope, provenance fields and single-engine API. Minimum eligibility, correction and deletion protections precede automatic derived writes. Stack 3 consumes those controls before capture. Stack 4 consumes proven permissions, freshness and revision checks before background inference. Stack 5 qualifies the integrated product without erasing earlier partial or failed evidence. The original [eight-task drafts](README.md) remain reference material until the corresponding later stack prompts are written.

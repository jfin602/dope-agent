# MVP 5 — five-stack delivery roadmap

Status: Stack 1 source-qualified through its four scoped boundary receipts; Stack 2 prompts prepared, not executed; later stacks remain planned and unqualified. This roadmap organizes the owner-approved [context](../../CONTEXT.md) and [memory](../../MEMORY.md) contracts. The [Stack 2 orchestrator](stacks/02-useful-recall/ORCHESTRATOR.md) may run its six prompts in one authorized sequence, with a verified gate, receipt and scoped commit at each boundary.

| Order | Stack and user-visible result | Planned prompt boundaries | Gate before the next stack |
| --- | --- | --- | --- |
| 1 | [Data and authority](stacks/01-data-and-authority/README.md): text and voice share a fresh context engine | Baseline and lifecycle contract; fresh document schema and legacy-file rejection; one engine cutover; private mode and controls | New-schema validation, rollback and unsafe-path rejection; enabled/disabled behavior; no independently mutable `AgentContext`; private absence |
| 2 | [Useful recall](stacks/02-useful-recall/README.md): relevant older evidence returns without a chat selector | Version-5 upgrade and FTS5; eligible ranked retrieval; bounded snapshots; correction lifecycle; owner controls and bounds; then read-only activity/topic return | Old relevant fact and A → B → A fixtures pass; latest request intact; deleted, corrected, expired, private and unauthorized evidence absent |
| 3 | Permissioned screen grounding: the user can ask about a fresh, approved screen scope | Consent/status/scope/revocation; bounded transient X11 capture; verified local multimodal request; opted-in text/voice scenarios | Observation disabled means no capture; revoke and scope changes invalidate pending work; no raw frame on disk; synthetic-image proof before live screen claims |
| 4 | Background context: useful observations and summaries without slowing conversation | One prioritized coordinator; coalesced event work; validated provenance-bearing interpretations; bounded consolidation and full retention/controls | Interactive requests win; stale jobs cannot commit; forget invalidates derived records and indexes; resource and latency impact measured |
| 5 | Integrated qualification: reproducible evidence for real usefulness and privacy | Cross-stack fixtures; local-model and desktop tasks; installed/restart and resource qualification | Source, fake-provider, live-model, desktop, and installed results are distinguished; failed gates remain open |

## Boundary rules

- Finish and review one prompt before starting the next. Each prompt specifies a narrow deliverable, exclusions, observable acceptance, a receipt, and a commit boundary. The whole-stack Stack 2 authorization permits automatic progression **after** a passing boundary commit; a failed schema, privacy, deletion or permission check stops progression.
- Preserve the one authoritative SQLite hybrid document-relational engine. An immutable prompt snapshot, bounded RAM frame buffer, transient tool messages or rebuildable FTS index is not a second memory authority. Use the existing synchronous Rust, IPC, configuration, tool and voice paths until a measured feature need justifies a new mechanism.
- Keep storage and observation independent: `DOPE_MEMORY_ENABLED=false` creates and hydrates no persistent database; observation starts off; permission to capture does not grant permission to persist an interpretation. Isolated private turns cannot feed normal retrieval, jobs or logs. Never retain raw screenshots or audio by default.
- The v1 transcript, its IDs and its five-exchange behavior are disposable placeholders. Preserve the complete latest request, tool-backed history exclusions, exact-action approvals and cancellation semantics. Do not hold a database lock across model I/O, capture, audio or approval waits.
- Use isolated fixtures and source-built processes for early gates. Do not open, retire or overwrite the owner's real database, inspect a live screen, operate microphone/speakers, install or restart a service from a prompt that lacks the corresponding authorization. Report unavailable native/live evidence as open, not passed.

## Stack 1 decisions (accepted)

The [S1-P1 contract](stacks/01-data-and-authority/contract.md) traced the former dual-authority flow and chose a fresh document identity, disposable private turns and unchanged legacy-file rejection. Informational denied/failed-action outcomes return to the client without entering future context. S1-P2 through P4 implemented and source-qualified that decision; live and installed evidence remain separate.

## Planned handoffs

Stack 2 consumes Stack 1's stable version-5 document envelope and single-engine API. Its first prompt upgrades existing **version-5** stores transactionally; the owner-released v1 store remains rejected unchanged. Minimum eligibility, correction and deletion protections precede activity projections and later automatic derived writes. Stack 3 consumes those controls before capture. Stack 4 consumes proven permissions, freshness and revision checks before background inference. Stack 5 qualifies the integrated product without erasing earlier partial or failed evidence. The original [eight-task drafts](README.md) remain reference material until the corresponding later stack prompts are written.

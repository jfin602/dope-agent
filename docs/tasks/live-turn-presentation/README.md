# Live turn presentation — short implementation stack

**Status: three boundaries source/fixture qualified in an isolated worktree.** The [receipts](qualification/) record the grouped Slint turn, checked activity stream and integrated source/disposable component checks. Interactive native, loaded-model, physical voice, owner-profile and installed-service acceptance remain OPEN. The historical learner checkpoint remains MVP 4.1. The prompts below remain reusable instructions, not evidence for a stronger tier.

The [chat contract](../../CHATS.md#live-turn-presentation--source-and-fixture-qualified) governs the result: one visible turn contains the user message and time, truthful Working details, a divider and the answer. Verified completion collapses Working to Finished with measured duration. Working details are bounded desktop RAM for the open client session; completed saved/exported transcripts remain eligible user/answer pairs.

| Boundary | User-visible result | Commit after its gate |
| --- | --- | --- |
| [01 — Turn shell](01-turn-shell.md) | Retained and current turns share one layout; a neutral Working section collapses only on verified completion | `transcript 01: group live turns in Slint` |
| [02 — Safe activity feed](02-safe-activity.md) | Observed stages and validated tool outcomes appear in Working without exposing private payloads | `transcript 02: stream safe turn activity` |
| [03 — Integrated qualification](03-qualification.md) | Reload, chat switching, failure, approval, voice and export behavior have recorded evidence | `transcript 03: qualify live turn presentation` |

Run 01 → 03 in order with one writer for shared UI, IPC and inference files. Each passing boundary needs focused positive and negative checks, a short receipt under `qualification/`, staged-diff review and its own scoped commit. Stop on a failed identity, privacy, approval, cancellation or transcript-integrity gate. A fixture pass does not qualify native Slint, a loaded model, physical voice or the installed service. The [orchestrator](ORCHESTRATOR.md) is the execution prompt; preparing it is not execution authorization.

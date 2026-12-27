# Stack 3 — permissioned screen grounding

Status: P1–P5 source-qualified in scoped commits and receipts; real provider, native desktop, physical voice and installed qualification remain open. The [whole-stack orchestrator](ORCHESTRATOR.md) governed the authorized source run.

The authorized source run is recorded in the [P5 whole-stack handoff](../../qualification/stack-03-p05.md). The prompts below remain as the historical implementation specification; their starting anchors describe the pre-run source.

Stack 2 ends at `a39a8d4` on `codex/mvp5-stack2-run`. [P1–P6 receipts](../../qualification/stack-02-p06.md) establish version-6 exchange/correction authority, eligible FTS recall, bounded text and streamed-voice snapshots, owner controls and read-only A → B → A activity routing. The final `make verify` passed 180 tests with 5 ignored. Real-model relevance, physical voice, native desktop and installed behavior remain unqualified. Stack 3 must preserve those boundaries; the owner database is never a fixture.

| Prompt | User-visible increment | Source gate |
| --- | --- | --- |
| [S3-P1 — permission and scope state](01-permission-and-scope-state.md) | Observation starts off; grants, pause and revoke have explicit meaning | Same-user policy, bounded scope/exclusions, live epoch and separate storage consent; disabled means zero capture admission |
| [S3-P2 — owner controls and status](02-owner-controls-and-status.md) | The owner can see and change observation permission | CLI/IPC and Slint status, explicit grant/scope/pause/revoke, clear errors and restart-off behavior |
| [S3-P3 — transient X11 capture](03-transient-x11-capture.md) | A permitted on-demand question can obtain a fresh scoped frame | Bounded RAM, scope and exclusion validation, zero disabled capture, revoke purge and failed-closed X11 fixtures |
| [S3-P4 — local multimodal request](04-local-multimodal-request.md) | A configured capable local model can receive a synthetic image | Typed image body, size/budget checks, text fallback and exact provider proof recorded separately |
| [S3-P5 — grounded text and voice Ask](05-grounded-text-and-voice-ask.md) | An approved fresh screen can ground an interactive question | Pre-send epoch/scope/freshness checks, text and finalized voice parity, no image persistence and honest unavailable state |

## Starting anchors and exclusions

- `src/config.rs` — Ctrl+F `struct AgentConfig`: no observation setting yet; startup configuration is not live revocation.
- `src/protocol.rs` — Ctrl+F `pub enum Request`; `src/ipc.rs` — Ctrl+F `Request::MemoryDelete`: typed same-user IPC and existing approval pattern. IPC frames are bounded; image bytes stay inside daemon RAM.
- `src/context/agent_context.rs` — Ctrl+F `fn build_snapshot`; `src/inference/mod.rs` — Ctrl+F `fn ask_selected_inner`: one bounded context snapshot and ordered turn. `src/inference/request.rs` — Ctrl+F `fn build_with_tools`: text-only provider body today.
- `src/desktop/mod.rs` — Ctrl+F `Request::AskStream`; `src/desktop/settings.rs` — Ctrl+F `Settings`: replaceable Slint client and finalized voice path.

Read current source before using these anchors. [CONTEXT.md](../../../../CONTEXT.md), [MEMORY.md](../../../../MEMORY.md), [CONFIG.md](../../../../CONFIG.md), [TOOLS.md](../../../../TOOLS.md), [VOICE.md](../../../../VOICE.md) and [PRINCIPLES.md](../../../../PRINCIPLES.md) remain product authority. Stack 3 is **on-demand interactive grounding**. No background capture loop, automatic interpretation, derived memory write, new model instance, clipboard/key logging, cloud fallback, or general computer automation belongs here. The older [capture](../../04-working-context-and-capture.md) and [multimodal](../../05-multimodal-provider.md) drafts are historical references; their activity and hard-coded Gemma assumptions are superseded.

## Release to Stack 4

P1–P5 need source/fake-provider PASS with isolated policy, X11 and image fixtures. Revoked, expired, excluded, wrong-scope and private frames must never enter a new provider request. A frame already transmitted cannot be unsent; revoke must purge buffered frames and invalidate pending result/commit. **A screen-intent Ask is transient in Stack 3**, including its answer or text-only fallback, because the answer may quote visible screen text; no such exchange is saved even when general memory is enabled. A separate informed storage design belongs to Stack 4. The full latest user request, tool protocol and output reserve remain budgeted. A real configured provider's synthetic-image proof must precede any live-screen claim. Native Mint/X11, physical voice, live-model and installed checks are reported as separate gates and remain OPEN unless actually performed with the needed user consent and bounded resources. A source-qualified Stack 3 may hand its contracts to Stack 4 without claiming those live gates passed.

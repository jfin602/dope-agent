# Stack 5 P1 — qualification baseline and gates

Status: **baseline PASS; Stack 5 feature and external gates OPEN**, 2026-12-27. Branch: `codex/mvp5-stack5-run`. This documentation boundary starts at `3c797a8`, which contains the Stack 4 P8 commit `72a1cbc`. The P1 commit is named in P2's receipt.

## Exact starting state

Stack 4's committed chain is P1 `0cecdca`, P2 `3fe3971`, P3 `5b7d111`, P4 `052dd9f`, P5 `8ef8e28`, P6 `535ee50`, P7 `59b2a61` and P8 `72a1cbc`. Its [P8 receipt](stack-04-p08.md) records an isolated fake-provider PASS and `make verify` with 267 passed, 0 failed and 5 ignored. This is source evidence only. In the current source, `Agent::run` polls IPC and sleeps; it does not construct or call `ObservationWorker` or `ConsolidationWorker`. Their non-test call sites are absent. The native X11 source is used only by on-demand screen questions; the background inbox has no native event producer. Observation and interpretation storage still start off. General persistence is opt-in.

The authoritative SQLite engine is `user_version=8`: completed exchanges, corrections, derived documents and edges, owner reuse edges, a clear cutoff, consumed-source markers and rebuildable FTS indexes. It upgrades accepted v5 to v6 to v7 to v8, accepts v6/v7 along the remaining path and rejects v1, unknown and corrupt stores without resetting them. Disabled persistence uses `:memory:`; this inventory did not open an owner database. The owner configuration says `DOPE_MEMORY_ENABLED=false`, and no `~/.config/dope-agent/memory.db` file was present at inventory time.

Read-only local inventory: configured `DOPE_AGENT_MODEL=gemma-4-26b-a4b-qat`, endpoint `http://127.0.0.1:1234/v1/chat/completions`. A bounded GET of that already-running provider's model list did not advertise the **exact** configured ID; it advertised `google/gemma-4-26b-a4b-qat` among other IDs. No model was loaded or substituted and no image POST was made. The owner's `dope-agent.service` was active at PID 1304, using `/home/jfin/.local/bin/dope-agent` which resolved to release `0.1.0-f74c893b8efb`; the binary hash was `6b3e137d16a698cfaed3ef6757ee7461577ad552a2c84b615a98b9487e4d00c7`. An owner desktop process and managed speech workers were present. The session reported X11 on display `:0`. This is identity inventory, not proof of the branch's installed behavior. No owner service or process was changed.

## Acceptance matrix

| Tier and gate | Required evidence and dependency | Current result / permitted fixture |
| --- | --- | --- |
| P2 native transport and target | Receive deadline and preallocation size bound, strict target checks; opted-in ordinary selected Mint/X11 test window for native PASS | OPEN; adversarial in-process transport fixtures can establish source safety, but no window was named for live capture |
| P3 visible native events | P2 native PASS before an X11 producer; visible same-executable client, current grant and status ACK | OPEN; fake hints may test admission while production subscription stays disabled |
| P4 production scheduler | P2/P3 for observation; independent persistence/idle policy for text-only consolidation; single reasoning lane and safe settlement | OPEN; source-built daemon and fake provider only |
| P5 derived recall | Current source lineage, bounded relevant selection, live screen authority and transient tool-free answer when screen-derived | OPEN; same-engine disposable SQLite and exact fake-provider inputs |
| P6 integrated source | P2–P5 source gates, `make verify`, fake X11/provider, disposable home and SQLite | OPEN; never the owner's store |
| P7 exact provider | Exact configured model advertised, then two synthetic image probes and one synthetic coarse request | OPEN; currently exact ID absent, so no image POST is permitted |
| P8 native screen and physical voice | P2/P3/P6/P7 and a named live window/session plus product grants; voice can be scoped separately | HELD; no live window or physical voice session was named |
| P9 installed and resources | Named isolated or owner install target; P8 visual/voice PASS for paired observation impact | HELD for install and metrics; read-only inventory is allowed |
| P10 final decision | Review receipts by source, real provider, native, voice, installed and measured tiers | OPEN; full PASS requires direct evidence at every mandatory gate |

The live envelope, if separately named, is one non-sensitive selected window, at most two captures and four model calls over at most five minutes; frames remain RAM-only under 4 MiB each and no raw media enters receipts. Synthetic provider proof is bounded to two probes plus one coarse request, each with existing request timeout and size limits. Disposable SQLite payloads stay under the engine's 16 MiB logical cap; physical file growth is measured separately. Stop/revoke, close the disposable window, stop isolated processes and remove only task-owned disposable artifacts at completion. No live test scope was supplied with this invocation, so these are ceilings for a later scoped run, not permission to start one.

## Repeatable source baseline and open limits

Use `git status --short --branch`, `git merge-base --is-ancestor 72a1cbc HEAD`, focused tests named in each prompt, `make verify`, then `git diff --check` and a scoped staged diff before each accepted commit. Keep owner checkout edits and service untouched. Phase 4's 4 MiB retained-frame check occurs **after** x11rb receives and allocates the raw reply; its five-second elapsed check is also after blocking replies. Ordinary multi-child app windows may be rejected. Native X11, real image, physical voice, installed restart and resource/latency results remain OPEN. `Settling` correctly blocks new reasoning work after uncertain transport, but only a test confirmation hook can clear it; a qualified production idle/termination signal or safe verified operator route remains OPEN. The Stack 4 P8 fixture cannot establish those facts.

Read-only review checked this baseline against Stack 4 P8 and source call sites. It confirmed the worker disconnect and migration chain, distinguished reachable on-demand screen questions from unavailable background observation, and identified stale Stack 4 wording in the grand orchestrator; that wording was corrected in this boundary. P1 made no feature-code change or live capture. `git diff --check` passed.

# Project Mentor Mode — implementation prompt stack

**Source implementation integrated on `codex/mentor-integration`, 2026-12-28; main remains unchanged.** The owner authorized this run. The shared MVP 5 engine and v1 migration are integrated; Tasks 01–06 are source-qualified, Task 07's runner passed local OS fixtures, and Task 08 connects separate terminal opt-in, exact approvals and sandbox execution through IPC/tool dispatch. Task 09's owner-authored learning notes and compact verified diagnostic records are source-connected and fixture-qualified. Task 10's [integrated receipt](qualification/10-integrated-2026-12-28.md) records the cross-brain source and local OS checks; [synthetic desktop](qualification/10-synthetic-desktop-2026-12-28.md), [native Cinnamon/X11](qualification/10-native-desktop-and-provider-preflight-2026-12-28.md), [clean-profile install](qualification/10-clean-profile-installed-2026-12-28.md), [packaged speech](qualification/10-native-speech-probe-2026-12-28.md), [button tooltips](qualification/10-button-tooltips-2026-12-28.md), [exact-model resource gate](qualification/10-exact-model-resource-2026-12-28.md) and [isolated switch measurements](qualification/10-isolated-switch-resources-2026-12-28.md), and [owner-installed core](qualification/10-owner-installed-2026-12-28.md) follow-ups record their separate results. Public selection is available through typed IPC/CLI with exact root confirmation; desktop creation/selection, selected-brain Memory and trusted project teaching policy are source-connected. The tested native project flows, isolated package/restart, prerecorded speech and disposable-profile CLI/IPC switch checks passed; the owner-installed core project lifecycle and one desktop tooltip passed; physical voice, installed diagnostics and full-product resource acceptance remain open. Exact-model live qualification is held because loading it filled swap and was cancelled. Selecting a registered project automatically enables Mentor Mode; there is no mode toggle. The general assistant remains available. [PROJECTS.md](../../PROJECTS.md) and [MENTOR.md](../../MENTOR.md) are product authority.

## Verified source baseline

Read root [AGENTS.md](../../../AGENTS.md), [PRINCIPLES.md](../../PRINCIPLES.md), [ROADMAP.md](../../ROADMAP.md), [ARCHITECTURE.md](../../ARCHITECTURE.md), [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [CONFIG.md](../../CONFIG.md), [TOOLS.md](../../TOOLS.md), [COURSE.md](../../COURSE.md), [VOICE.md](../../VOICE.md), and the [MVP 5 stack](../mvp5/README.md) again before implementation. This baseline describes inspected main source, not feature acceptance.

- `src/config.rs` constructs one global optional `MemoryStore` and one `AgentContext`. `src/memory.rs` has SQLite v1 `exchanges`, without the planned document schema or FTS. `src/context/mod.rs` exposes the five-exchange history and budget, not `ContextEngine`.
- `src/inference/mod.rs` uses a global turn lock and global history. `src/protocol.rs` has no project, brain or selection-epoch messages. `src/ipc.rs` memory list/delete and approvals target the general store. Streaming cancellation exists but cannot fence a project switch.
- `src/tools/read.rs` grants one explicitly selected file, not a directory. `src/tools/write.rs` has a separate exact destination. There is no terminal tool or OS sandbox.
- `ui/assistant.slint` has a literal “Dope Agent” title and fixed 460px header geometry. `src/desktop/mod.rs` handles Settings/Memory and voice workers; no Projects page or authoritative project state exists.
- Existing `codex/mvp5-*` worktrees and receipts are possible integration candidates. Their names and source tests do not prove that MVP 5 is merged, accepted or installed. Audit each branch and receipt before reuse. Do not merge them as a side effect of this planning task.

## Dependency graph and shared contract

The integration owner first freezes a typed contract for `BrainId = General | Project(stable_id)`, a daemon-owned active selection, a monotonic scope epoch, a per-turn immutable brain/epoch capture, and brain-qualified memory IDs. Project management requests contain validated metadata only. Selection responses carry the confirmed ID/name/root/epoch; clients never optimistically change the header. A selection waits for verified turn, approval and speech settlement or returns a visible busy/settling result. A new project remains unselectable until its private database and working context are ready. Creating a project is not selecting it.

The selected project has `~/.config/dope-agent/projects/<stable-id>/project.json` and its own `memory.db`. The general database remains `~/.config/dope-agent/memory.db`. All brains use the same context-engine schema, migrations, FTS, retrieval, retention and controls. Registry metadata is not memory. Project creation atomically provisions its private brain and opts into project persistence independently of the general memory flag; only explicit private turns use transient context. No database is placed in the project source tree. Directory reads, terminal, screen and writes are distinct permissions.

```text
verified MVP 5 01–02 ──> 01 registry/brain creation ──> 02 Projects page
01 + verified MVP 5 03 ──> 03 brain routing + confirmed root grant ──> 05 workspace reads
02 + 03 + 05 ──> 04 UI activation
05 ──> 06 teaching ──> 09 learning records (also needs MVP 5 controls)
shared interface freeze ──> 07 isolated sandbox runner
05 + 06 + 07 ──> 08 terminal wiring
02–09 ──> 10 Mentor qualification; MVP 5 observation gates stay separate
```

MVP 5 [01 migration](../mvp5/01-document-schema-and-migration.md) and [02 sole authority](../mvp5/02-single-authority.md) are hard gates before Task 01 creates a project DB. [03 retrieval](../mvp5/03-index-and-retrieval.md) is a hard gate before Task 03. Task 09 additionally needs [07 consolidation and controls](../mvp5/07-consolidation-and-controls.md) or an accepted equivalent for provenance, correction, forget and retention. MVP 5 observation/background [04–08](../mvp5/README.md) qualify separately: if present, Task 10 tests brain/epoch fences on that work; if absent, Mentor still requires screen permission to remain off. If a prerequisite is absent, stop that dependent task and report BLOCKED; this stack does not silently authorize executing the MVP 5 prompts or building a second engine.

## Prompt order and ownership

| Prompt | Outcome | Main source owner |
| --- | --- | --- |
| [01 — Registry](01-project-registry-and-databases.md) | Private manifests and DBs, stable IDs, safe create/list/rename/unregister; activation disabled | `src/projects/`, project config-path helper |
| [02 — Projects management UI](02-project-selector-ui.md) | In-window Projects page and folder workflow; selection disabled until 03 and 05 | `ui/assistant.slint`, `src/desktop/projects.rs` |
| [03 — Brain routing](03-mentor-routing-and-memory.md) | Separate engine instances, atomic selection/root grant and epoch, brain-bound Ask/Memory/voice | `src/config.rs`, `src/context/`, `src/inference/`, `src/ipc.rs`, `src/protocol.rs` |
| [04 — UI activation](04-ui-selection-and-memory.md) | Confirmed title and selected-brain Memory, safe switch flow | `src/desktop/mod.rs`, `src/desktop/projects.rs`, `ui/assistant.slint` |
| [05 — Workspace reads](05-workspace-read-grants.md) | Confirmed bounded regular-file subtree read, revoke | `src/tools/workspace_read.rs`, inference tool dispatch |
| [06 — Teaching](06-mentor-teaching.md) | Trusted learner-first prompt in text/voice, verified progress boundaries | prompt assembly/inference |
| [07 — Sandbox runner](07-terminal-sandbox.md) | Tested isolated diagnostic runner with no model-facing activation | `src/tools/terminal_sandbox.rs` and fixture tests |
| [08 — Terminal wiring](08-terminal-integration.md) | Separate opt-in, exact approval and sandbox-only diagnostic proposals | IPC/protocol/inference/desktop integration |
| [09 — Learning records](09-learning-memory.md) | Provenance-bearing project learning within sole engine | context engine/inference |
| [10 — Qualification](10-integration-qualification.md) | Cross-brain, native UI, voice, sandbox and privacy receipts | tests/docs; integration owner |

Every prompt names its commit boundary and required evidence. Preserve unrelated work and the existing learner checkpoint. A future executor must not treat a documentation-only prompt or an unrun test as PASS.

## Concurrency matrix

| Pair or lane | Safe overlap | Boundary |
| --- | --- | --- |
| Read-only storage/UI/security/test reviews | Yes | Independent reports; no Git writes |
| 01 registry and MVP 5 01–02 | No | Reuse the accepted common engine constructor/schema; do not create a placeholder DB |
| 01 registry and MVP 5 03 | Yes, only after MVP 5 01–02 and in separate worktrees | Agree engine API and `BrainId`; keep schema ownership singular |
| 02 UI management and MVP 5 03 | Yes, separate worktrees | 02 does not activate selection or edit shared protocol |
| 03 brain routing with 02 UI management | Yes after 01 interface freeze | One integration owner handles `src/desktop/mod.rs` and protocol drift |
| 04 UI preparation with 05 workspace read | Yes after 03 | UI-only work may overlap in separate worktrees; activation commit waits for 05 |
| 07 sandbox runner with 01–06 or 09 | Yes after interface freeze, in isolated worktree | 07 owns only new runner/tests; 08 alone wires it into IPC/tool loop |
| 06 teaching with 05 workspace read | No | Both touch prompt/tool integration; finish 05 first |
| 08 terminal wiring with 03/05/06/09 | No | Shared IPC, permissions and inference; serialize |
| Schema migration, registry deletion, project switch/approval transitions | No | One writer, focused negative tests and review at each gate |
| 10 qualification/reviews | After convergence | Read-only parallel review is fine; one integration owner commits |

No concurrent Git writes to `main`. Parallel implementation uses separate worktrees with disjoint source ownership, then one integrator reviews and merges accepted work. No tests use the real `memory.db` or actual project databases.

**Execution order:** freeze the shared interface; 07 may run independently. After accepted MVP 5 01–02, run 01, then 02 and accepted MVP 5 03 may proceed independently; 03 follows both. Then 05; 04 and 06 in separate owned files; 09 after the MVP 5 controls gate; 08 after 06/07 and serialized with 09; finally 10. The numeric labels group the original feature areas, so dependency arrows take precedence over filename order.

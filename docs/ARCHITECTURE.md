# System architecture

This document separates observed source behavior, the immediate desktop MVP, and later extensions. See [ROADMAP.md](ROADMAP.md) for milestone gates and [COURSE.md](COURSE.md) for learner exercises.

**Chat follow-up in isolated source:** [CHATS.md](CHATS.md) defines user-created conversations and exportable completed transcripts within each existing brain database. The [ordered stack](tasks/chats/README.md) has added brain-and-chat leases to Ask and finalized voice, chat-filtered snapshots, owner controls and a previewable Markdown exporter without a second store. Source/fixture checks passed; loaded-model, physical voice, owner-profile and installed acceptance remain open.

**Current project-knowledge branch:** One `ContextEngine` implementation now holds source metadata and cited derived facts in each selected project's physical brain. `src/projects/docs.rs` bounds secure document discovery; `src/inference/project_knowledge.rs` schedules lower-priority extraction; `src/projects/selection.rs` binds the brain, root and epoch; `src/desktop/projects.rs` presents confirmed status. Selection prepares Terminal Diagnostics only after OS sandbox preflight, while each command still needs exact approval. [Integrated qualification](tasks/mentor-mode/project-knowledge/qualification/06-integrated.md) separates source, local sandbox and disposable Slint evidence from live-model and installed gates. The table below retains historical MVP 1 components where named.

## Implemented source behavior

| File | Responsibility today |
| --- | --- |
| `src/main.rs`, `src/commands.rs` | CLI dispatch and output for Ask, selected paths, memory list/delete, status commands and help |
| `src/agent.rs` | Daemon loop, startup configuration, IPC polling and signal shutdown |
| `src/ipc.rs`, `src/protocol.rs` | JSON-over-Unix-socket request/response and approval exchange, same-UID peer check, mode-0600 socket, bounded framing, one daemon lock, up to eight workers |
| `src/context/engine.rs`, `src/context/agent_context.rs`, `src/context/context_budget.rs` | SQLite authority and bounded per-turn formatting; estimated prompt budget; complete latest request |
| `src/inference/mod.rs`, `src/inference/request.rs`, `src/inference/provider.rs` | Turn ordering, budgeted chat-completion JSON, blocking local HTTP, structured tool parsing, typed preflight and bounded sequential loop |
| `src/tools/read.rs` | Exact selected-file grant, bounded UTF-8 prefix read and model-argument validation |
| `src/tools/inspect.rs`, `src/tools/open.rs`, `src/tools/write.rs` | Read-only Linux facts, validated launch targets and scoped text writes |
| `src/config.rs` | Agent-home path derivation; optional `config.env` reading; defaults, validation and startup configuration |
| `src/context/engine/project_source.rs`, `src/context/engine/derived.rs` | Validated project source revisions, evidence edges, derived facts, retention, correction and forget |
| `src/logging.rs`, `Makefile`, `packaging/` | Logging, build/verify, development service controls, and offline Mint installer inputs |
| `src/desktop/mod.rs`, `ui/assistant.slint` | Desktop Ask, path fields, exact-action approval/denial, optional memory inspector, Pin and close-to-hide |
| `src/desktop/activation.rs`, `src/desktop/x11_position.rs`, `src/desktop/x11_sticky.rs` | Single-instance activation, X11 corner placement, native-handle Sticky and focus requests |

`src/ipc.rs::request_with_approval` sends typed requests, exchanges approval decisions on the same stream and receives a final `Response`; `src/commands.rs` prints model text, bounded memory previews or an error. The daemon's working history survives separate CLI calls and client exit. When persistence is enabled, the newest five completed durable exchanges are restored on restart; otherwise the working history starts fresh. Tool-backed final answers are omitted from later tool-enabled prompts to avoid stale observations. Prompt selection adds the system message and complete latest user message, then newest consecutive pairs that fit a conservative estimate. That estimate is not a provider tokenizer guarantee.

Configuration is loaded once at daemon startup. The `~/.config/dope-agent/config.env` loader is implemented and a missing file uses defaults. The offline installer creates a bundled Balanced voice config only for a new profile. Memory defaults on for new profiles; explicit false remains off. When `DOPE_MEMORY_ENABLED=true`, the daemon opens one private SQLite store and passes its shared handle through configuration to IPC workers; the database mutex is held only for the final insert/retention transaction. User-initiated list/delete commands open an existing store even with persistence disabled, without creating one. Delete waits for the Ask turn lock, commits one ID, and rebuilds enabled working context from surviving durable pairs before releasing that lock. Socket and lock remain under `$XDG_RUNTIME_DIR`. The C6 package includes a systemd user unit and desktop launcher; installation does not start the service.

The IPC frame cap is 4096 bytes in both directions. Model HTTP timeout is 120 seconds and each Ask client read timeout is 180 seconds; an approval wait is capped at 60 seconds. A separate turn lock serializes Ask calls; the conversation mutex is released during HTTP. An oversized reply can fail IPC delivery after the exchange was appended to working history. These are observed limits, not a reason to redesign the daemon for MVP 1.

## Immediate desktop MVP architecture — Slint selected

```text
Cinnamon shortcut
        |
Rust desktop client (src/desktop/mod.rs)
        |
Slint UI (ui/assistant.slint) ---- X11 adapters (position + Sticky)
 input / reply / error                       | placement / WM state / focus
 frameless / drag / Pin / Sticky
        |
streamed Ask IPC (legacy CLI also uses request_with_approval)
        |
existing daemon ---- bounded context ---- local model provider
```

Slint owns rendering and the event loop; Rust owns callbacks, client lifecycle, IPC and narrow native window behavior. The desktop client, Slint markup and build integration are implemented. The existing CLI and daemon stay intact.

The source GUI hosts retained chat turns, the current request and streamed model answers in the same window with optional chat navigation, a compact current-chat indicator and an export preview. Hiding it does not reset daemon memory or cancel an in-flight request. A worker uses blocking streamed Ask IPC for desktop text and voice; the legacy CLI retains its non-streamed path. The UI accepts progress only for the current request ID. Processing prevents another submission and errors return the input to a usable state. The source does not yet render a collapsible per-turn work section or receive general tool-activity events.

### Window behavior contract — Mint/Cinnamon/X11

| Requirement | Approach | Meaning |
| --- | --- | --- |
| Borderless custom popup | Slint `Window` with `no-frame` | No system title bar |
| Drag by header | Slint `WindowMoveArea` | Text field and buttons remain interactive |
| Corner placement | Slint `Window::set_position()` plus X11 RandR monitors and EWMH work area | Once at launch, flush with the bottom-left usable corner; X11-first |
| Pin / unpin | Slint `always-on-top` | Above other windows, not necessarily every workspace |
| Sticky / unsticky | Thin X11/Cinnamon window-manager adapter | On all virtual workspaces, not necessarily on top |
| Dismiss / reopen | Cinnamon shortcut + single-instance client behavior | No daemon context reset |

Pin and Sticky are **independent** and both off by default. Never claim all-workspaces Sticky is a portable Slint property or promise programmatic positioning under Wayland. Verify on Cinnamon/X11 and isolate platform code from inference.

Positioning uses `x11rb` because Slint 1.19 exposes physical window size and placement but not monitor geometry or Cinnamon's usable area. The pointer monitor is preferred, then the primary monitor. The current desktop's `_NET_WORKAREA` is intersected with that monitor; if absent, the full monitor is used. EWMH work areas span the whole desktop, so panel reservations on one monitor may also inset another. If geometry is unavailable or the window cannot fit, the error is logged and Cinnamon chooses placement. Sticky uses Slint's native X11 handle, requests `_NET_WM_STATE_STICKY` and `_NET_WM_DESKTOP`, and confirms the effective sticky state. Cinnamon kept `_NET_WM_DESKTOP` at the current workspace while the window was visibly present on another workspace, so that property alone is not the success check. An earlier source build was checked on one 1920×1200 X11 monitor at (0, 860), including header drag, Pin/Sticky independence and hide/reopen state restoration. This MVP 2 source build opened at (0, 780) with a 460×420 window; path entry and exact write approval/denial were exercised. Multi-monitor behavior and the installed build remain unverified.

Docs: [Slint Window](https://docs.slint.dev/latest/docs/slint/reference/window/window/), [WindowMoveArea](https://docs.slint.dev/latest/docs/slint/reference/window/windowmovearea/), [Rust positioning](https://docs.slint.dev/latest/docs/rust/slint/struct.Window), [Slint Rust integration](https://docs.slint.dev/latest/docs/rust/slint/).

A reachable daemon and local model are required for live Ask. Keep existing CLI behavior, show provider/IPC/oversize errors, and never freeze the GUI while waiting on HTTP.

### Desktop answer presentation contract

The Slint answer area renders ordinary Markdown structure in text and voice replies: headings, paragraphs, emphasis, lists and fenced code should be visually distinguishable rather than shown as raw markup. Streamed updates may appear at complete sentence or Markdown-line boundaries; the final answer must flush any remaining text exactly once. A malformed or unsupported fragment falls back to readable plain text. Styling is a client presentation step: IPC, saved exchanges, citations and speech receive the original answer text, and no renderer may turn answer content into a tool permission or executable action. This contract applies equally to General and selected-project turns. Verify a source-built desktop with a representative structured answer and then the actual installed binary; a source test alone does not establish installed behavior.

**Planned live turn layout:** Keep the answer renderer below a separate, collapsible Working section in the same turn. Add bounded, turn-ordered status and validated tool-action summaries over the existing same-user stream; the daemon remains the authority for action state, approval and final settlement. Rust desktop state rejects stale brain/chat/turn events and keeps the disclosure available during approval. Verified completion collapses it and shows measured duration; failure, cancellation and uncertain settlement retain their real labels. Work details stay in client memory for the open desktop session and never enter the context engine or Markdown export. The provider parser currently ignores `reasoning_content`, and the IPC stream has no general tool-activity event; neither is a current UI feature. See [CHATS.md](CHATS.md#live-turn-presentation--planned-not-implemented) for the presentation and privacy contract.

## Projects management and per-project brains (2026-12-28)

**Merged source, 2026-12-31:** Confirmed selection preflights the sandbox and prepares a RAM terminal grant when available; each exact Git/Cargo command retains one-use approval. The bounded documentation map and source-linked unverified project facts live in the selected project brain, with current-revision checks before recall. The [07 curated-context follow-up](tasks/mentor-mode/project-knowledge/07-curated-context.md) remains open: authorized code reads, idle project text curation independent of Screen monitor, logical `PROJECT.md` and General `MEMORY.md`, and recurring accuracy review are not implemented. No separate files, second memory authority or source-workspace writes are implied.

The `ui/assistant.slint` header shows the confirmed selected project name or `Dope Agent`; a top-row **Projects** button opens a page *inside that Slint window* for listing and creating projects from an existing or explicitly newly created folder. Selecting a project is the sole switch into Mentor Mode. Rust/IPC own the authoritative active project ID, and the header shows the current project's display name; returning to general shows `Dope Agent`. Preserve Pin/Sticky, drag, settings, current memory inspector and voice behavior, with adaptive header spacing/long-name handling. The registry, separate private databases, in-window management page, brain routing, confirmed public selection and bounded workspace reads are in `main`. Native Cinnamon/X11 checks passed for the tested project creation/selection, title, Memory/Settings navigation and independent Pin/Sticky toggles with a disposable profile; the owner-installed core project lifecycle and desktop tooltip passed separately. Drag/focus edges, live voice and installed diagnostics remain open.

Each project registration uses `~/.config/dope-agent/projects/<stable-id>/project.json` for non-memory registry metadata and its own `memory.db`, **physically separate** from the existing general brain and every other project. A single versioned ContextEngine implementation is constructed for each brain. Brain identity and scope epoch travel with every typed Ask, memory inspection, tool action, stream and job; the daemon prevents cross-brain conversation leakage and settles old work on switch. Project selection confirms folder read scope and prepares a daemon-RAM terminal grant only after sandbox preflight. That grant is tied to the current brain, root descriptor and epoch; screen capture remains separate. Exact diagnostic proposals use one-use approval and the qualified read-only OS sandbox; revoke cancels active work. [PROJECTS.md](PROJECTS.md), [MENTOR.md](MENTOR.md) and [task stack](tasks/mentor-mode/README.md) are the detailed authority. The MVP 5 common ContextEngine and project routing are integrated. Every admitted IPC request captures a brain lease; project memory list/delete require a matching brain and epoch, and background General work holds the same switch fence. Desktop selection uses confirmed secure workspace reads.

The [Mentor online research plan](tasks/mentor-mode/google-ai-overview-tool.md) would reuse that brain/epoch fence and the existing bounded tool-result loop. Its technical browser choice is Playwright Core with Chrome Headless Shell in the offline package; Rust would still own permissions and the transient result. Google's Search robots instructions block the proposed automated AI Overview retrieval. No browser runtime, research tool or second context store is implemented.

## Subsequent MVP boundaries

**MVP 2 — Rust-native Pi-style agent loop (implemented in source):** `Request::Ask` can use relevant read-only `inspect` and proposed `open`; a selected file enables `read`; a selected text destination enables `write`. A file turn requires a successful read before other tools or final text. The selected-path request can combine read and write. Model-facing tools, Rust handlers and IPC remain distinct.

```text
Slint / CLI -- typed Ask and optional selected paths --> daemon
                                                       |
                                               budgeted model request
                                                       |
                                          final text OR tool_calls (IDs)
                                                       |
                                           preflight all names/args/grants
                                                       |
                                       sequential tool calls, approvals for
                                          each actual launch or write
                                                       |
                                       bounded matched role=tool results
                                                       |
                                                model continues
```

**Wire contract:** OpenAI-compatible function schemas, assistant `tool_calls` with stable unique IDs, and matched `role: "tool"` results. For Gemma 4, native call markup returned as text is parsed into the same validated call type; structured Qwen calls retain their existing path. At most four rounds/eight calls; provider replies, arguments, tool output and context are bounded. File reads return a UTF-8 prefix plus `truncated`; earlier tool-backed answers are omitted from later tool-enabled turns. Tool calls and results are transient; completed informational denials may enter working history, while only successful completed pairs enter durable memory. A separate turn lock orders requests while the history mutex is released during HTTP, file I/O and confirmation waits.

**Approvals:** `src/ipc.rs` exchanges a random one-use approval ID and exact action summary over the same authenticated Unix stream. The daemon checks the peer UID, restricts the socket to 0600 and waits at most 60 seconds. Denial, disconnect, expiry or ID mismatch performs no launch/write. The Slint event loop remains responsive while its worker awaits the user; the CLI asks explicitly. `open` accepts HTTP(S) URLs or validated installed `.desktop` IDs and invokes fixed launchers without a shell. `write` accepts up to 2048 bytes at a selected `.txt`/`.md` path and checks the pre-approval file identity before atomic same-directory replacement. A same-user concurrent swap between check and rename remains a narrow race. See [TOOLS.md](TOOLS.md) for exact limits and acceptance evidence.

**MVP 3 persistence:** configurable atomic saving of completed successful exchanges at `~/.config/dope-agent/memory.db`, newest-five restoration before IPC, and owner-only list/delete controls in CLI and popup are implemented. Each daemon start constructs a fresh working context; the database remains separate from prompt selection. Listing uses ten-entry preview pages within the IPC frame limit. Deletion requires an explicit client confirmation and the daemon's one-use approval exchange. See [MEMORY.md](MEMORY.md) and [CONFIG.md](CONFIG.md).

**MVP 4 voice:** P1–P3 add disabled-by-default Voice Lab configuration, bounded final WAV STT, Pocket TTS, native push-to-talk capture/playback and one shared Ask/history path. P4 adds `Request::AskStream`, bounded SSE assembly, typed 4096-byte IPC stream frames with turn/event IDs, complete-batch tool validation and a two-phrase desktop speech queue. P5 adds same-user `CancelTurn`/`TurnStatus` IPC, exact active turn ownership, cooperative stream abort, checks before actions and persistence, and an explicit uncertain settlement state after transport failure. P6 adds an optional desktop-owned X11 passive key grab, validates named Pulse devices before opening them, and admits a captured follow-up after the prior turn settles. A quick voice-key tap toggles the focused popup, while a hold of at least 300 ms begins capture and release finalizes speech. The single-instance desktop activation socket remains show-only. The daemon retains one ordered inference turn; Ping and status remain responsive while it runs. Legacy CLI/text Ask and exact approvals remain. Voice Ask adds a request-scoped instruction for one or two concise spoken sentences; text Ask and stored history keep the base prompt. The server's generated WAV is a shared slot, so this client serializes synthesis across turns and assumes dedicated Voice Lab use. Tool-free answer content can play before provider completion only with the explicit, locally verified LM Studio `reasoning_effort: none` setting; default streams speak final text. Reasoning, tool rounds, code and structured text are excluded from early speech. The local stop and daemon settlement are separate; backend termination after transport abort is not independently guaranteed. [VOICE.md](VOICE.md) and the [MVP 4 receipts](tasks/mvp4/qualification/orchestration-progress.md) give evidence and limits.

**Bundled Balanced migration (C2–C6):** the daemon starts a background lifecycle for explicitly selected managed Moonshine and Pocket workers after binding IPC. It checks pinned assets and runtime identity before reporting typed loading, ready, unavailable with reason, or disabled status. Each worker is an owned child with an inherited private Unix socketpair, exact PID and epoch; the daemon polls for exits, retries at bounded intervals, and kills/reaps only its children on cancellation, failure or shutdown. Text Ask and status do not wait for model load. The desktop retains capture/playback and exact-turn settlement; external Voice Lab remains an explicit separate selection. C6 builds one hashed offline archive from the C1 manifest and release executable, installs versioned application files outside the agent home, atomically switches `current`, and provides `previous` rollback. A new profile receives the managed Balanced config after validation; upgrades leave existing config untouched. Settings shows observed worker state and a distinct reasoning-server reachability check. C3's historical partial result and the original P7 spoken-turn failure remain unchanged; physical microphone-to-speaker qualification belongs to C7. See [the C6 gate](tasks/c-managed-tts/qualification/C6-installer-and-settings.md).

**Delayed acknowledgement maintenance:** desktop-only request state owns a two-second monotonic deadline and invalidation token. A Slint timer may display the cue and enqueue it on the existing serial speech worker; it holds only a weak queue sender, so fast answers and speech completion never wait for the timer. Answer phrases and terminal results invalidate the cue before answer speech is queued. Text and voice still use one ordered Ask, with unchanged provisional/final and memory boundaries. See [VOICE.md](VOICE.md).

**MVP 5 unified context engine (source-integrated; live qualification open):** the integrated source migrates the known private v1 general SQLite store without losing IDs or records and replaces independent mutable `AgentContext` history with one context-engine authority. Project brains will reuse that schema with isolated working contexts and per-brain retrieval when Mentor routing is implemented. Prompt-building and budget logic remain stateless snapshot assembly. Text, voice, permitted desktop observations and eligible user-authorized evidence enter the same document lifecycle. Disabled persistence uses SQLite in memory. The daemon owns capture policy, provenance, retrieval, consolidation and one reasoning-model scheduler with interactive priority. See [CONTEXT.md](CONTEXT.md), [MEMORY.md](MEMORY.md) and [MVP 5 prompts](tasks/mvp5/README.md). **MVP 6** qualifies end-to-end usefulness including screen-grounded voice; **MVP 7** is the companion overlay, not another agent or memory system.

## Context-engine data flow (MVP 5 target)

```text
text / finalized voice / permitted desktop evidence
                  |
        validate + apply policy
                  |
    one daemon-owned ContextEngine
    SQLite documents + provenance + FTS5
                  |
         immutable bounded snapshot
                  |
     single ordered reasoning provider
                  |
    validated result / completed exchange
                  |
         ContextEngine transaction
```

A context snapshot is not a second mutable history. A model request has temporary messages and optional bounded visual inputs. Background inference is scheduled by the daemon; capture events are coalesced and stale results cannot commit. No DB transaction or mutex spans model I/O, audio, approval waits or capture. Existing synchronous Rust and worker ownership remain the starting point; add no new runtime without demonstrated need. The existing speech coordinator remains independent of memory authority. Permission and observation freshness are evaluated at capture, commit and prompt use.

## Future companion presentation architecture (MVP 7–9; planned)

```text
                   one Rust daemon
             memory / inference / tools
                         |
                  same-user IPC
           +-------------+-------------+
           |             |             |
       full Slint GUI    pet overlay   CLI
       settings, grants  appearance    text
           |
       MVP 4 voice coordinator
       owns microphone and playback
           |
       verified turn-scoped state -> animation adapter
```

The existing `src/desktop/mod.rs` / `ui/assistant.slint` is a real **popup**, not an implemented animated pet. Preserve it as a full settings/memory/approval client. The future overlay must not create a second agent loop, duplicate persistent memory, capture an independent microphone stream or authorize tools. Presentational events are bounded and keyed by actual turn identity; stale events cannot reset state. Speaking follows actual playback, awaiting approval never means approved, cancelling never guesses that the provider settled.

Keep Slint as the desktop toolkit, but separately qualify transparent animation, shaped input/click-through, focus, drag, Pin/Sticky, monitors and resource use on Cinnamon/X11. Extend narrow native X11 adapters if necessary, never the agent core to accommodate a cosmetic renderer. User packs are local untrusted **declarative assets**, validated against path escape, hostile archives, type/size budgets and scripts before they can render. The selected cosmetic pack cannot access private memory or tool permissions. A future optional `~/.config/dope-agent/companions/` directory stays within the single user home without enabling memory. Details: [COMPANIONS.md](COMPANIONS.md), [CONFIG.md](CONFIG.md).

## Later extensions

Voice and streaming are MVP 4 requirements; unified document memory, topic/episode routing, indexed recall, bounded consolidation and opt-in screen grounding are MVP 5 requirements. MVP 7–9 add companions, local packs and optional community sharing; extended computer automation, other desktops and speculative coordination frameworks remain optional follow-on work. Introduce modules, traits, dependencies and an async runtime only when a feature demonstrates a need. Avoid holding a database transaction or memory mutex across model calls when persistence is added. Keep interactive work responsive and background work bounded.

Run as the current user. Keep sensitive data local by default; do not record raw audio, screenshots, clipboard data, secrets or arbitrary files automatically. The persistent agent home and transient runtime socket are separate. Use restrictive file permissions and privacy-safe logs as those features are implemented. Verify source checks, live model behavior, desktop behavior and eventual packaging separately.

**Experimental Mentor provisional path:** the source sends an evidence-free second request only after the admitted main turn owns the interactive lane and the exact loaded model advertises two slots. The temporary stream event has no context-engine write path; the main turn retains its brain lease, tool authority and final delivery checks. The feature is disabled pending [live qualification](tasks/mentor-mode/qualification/11-parallel-provisional-2026-12-29.md).

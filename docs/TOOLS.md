# Agent tools and Rust-native loop

**MVP 2 source and historical qualification:** All four core tools are implemented. An isolated daemon with the configured LM Studio model completed a selected README read, memory/disk inspection, denied write, and approved temporary text write. Open was proposed and denied; approved launch remained unqualified. The source-build Slint approval/denial UI was exercised on Cinnamon/X11; the installed daemon and desktop were not replaced for that checkpoint. Later installed and project work has separate evidence.

## Principles

Borrow Pi Coding Agent's small composable tool philosophy, but implement only the necessary loop in Rust. Do **not** embed Pi, Node.js/Bun, its session manager, extension system, provider registry, or an unrestricted shell tool. Reuse the existing daemon, Slint frontend, `Request::Ask`, LM Studio's OpenAI-compatible chat completions and bounded working history.

Keep distinct: (a) the few model-facing function schemas, (b) private internal Rust handlers and (c) typed client/daemon IPC. Avoid defining one IPC variant for each model tool.

## Model-facing tool vocabulary

| Tool | What it enables | Initial scope and authorization |
| --- | --- | --- |
| `read` | Read the first 4096 bytes of one selected UTF-8 regular file; mark truncation | Only a file/scope **explicitly authorized by the user**, with bounded output. A model-proposed path is not a grant. |
| `inspect` | OS, memory, CPU load, root disk, uptime and process count | Non-sensitive facts only by default. Sensitive environmental observation requires opt-in. |
| `open` | Open HTTP(S) URLs and installed desktop application IDs | Rust validates the exact target and asks for explicit approval before launch. |
| `write` | Create or overwrite selected .txt/.md files with at most 2048 UTF-8 bytes | Validate destination, content and overwrite policy; explicit approval before any side effect. |

Advertise only relevant enabled schemas. A file selection enables `read`; prompt terms enable `inspect` or `open`; a selected output path enables `write`. A required read happens before any other tool in that turn. One model-facing tool can invoke many internal Rust functions. Add `edit` or constrained `bash` only in a separately authorized future coding mode if warranted; no unrestricted model-generated shell execution in the default assistant.

## Project-selected Mentor Mode tools (source implementation)

**Integrated source follow-up, 2026-12-31:** Confirmed project selection prepares Terminal Diagnostics after successful OS sandbox preflight, while every exact command still requires one-use approval. A missing sandbox leaves diagnostics unavailable and project reads usable. The [project knowledge stack](tasks/mentor-mode/project-knowledge/README.md) also implements bounded document discovery and source-backed, unverified facts. Document text and model summaries remain untrusted and cannot grant tools. These changes passed source and disposable fixture checks; the running installed build remains a separate gate.

[PROJECTS.md](PROJECTS.md) and [MENTOR.md](MENTOR.md) define explicitly user-selected project folder scopes. Confirmed project selection atomically activates its private brain and a bounded read grant for the canonical root. The merged source also prepares a terminal grant in the same transition when the offline/read-only sandbox passes preflight; each exact diagnostic still needs one-use approval. The project-only `workspace_read` and `workspace_list` tools accept relative paths, use Linux `openat2` with beneath/no-symlink/no-mount rules, reject special files and invalid UTF-8, and cap one turn at four operations. Reads return at most 4096 UTF-8 bytes with an explicit truncation flag; listings return at most 24 names. The existing exact-file `ReadGrant` remains available in General mode. The project tools are source-tested, not yet native or live-model qualified. Diagnostic terminal commands execute under a proven Linux OS sandbox, not merely `Command::current_dir` and an allowlist. Normal mode retains only the present read/inspect/open/write tools; project files and model output cannot authorize access. No general shell or automatically executed source edits. Keep every request/action bound to trusted active brain ID and selection epoch, and prevent stale approvals after project switch.

For every normal model turn in a confirmed project, advertise `workspace_read` and `workspace_list` while that folder grant remains valid. Do not require a keyword such as "project" in the latest prompt: a follow-up about a worker may still need the same files. Questions about what a selected project is or what its parts do require a file-tool call before a model answer. Each proposed path still passes the grant, traversal and per-turn budget checks. General and revoked scopes do not inherit project file access.

The `project docs` CLI request maps named documentation entry points and bounded local design links with the same secure project-root open policy. Its 12-file/16-KiB-per-file/64-KiB-total/five-second caps are separate from the four-operation/4096-byte interactive tool budget. The response contains paths, sizes, coverage and unavailable counts, never excerpts. The source refresh records versioned provenance and concise facts in the selected brain's existing context engine; `project knowledge` and `project refresh` show status and request another generation. Selected Ask can cite only current, eligible facts. [PROJECTS.md](PROJECTS.md) records eligibility and owner controls.

Task 07's read-only runner passed the [integrated local OS fixture qualification](tasks/mentor-mode/qualification/07-sandbox-integration-2026-12-28.md) on this host. Task 08 connects a separate daemon-RAM Terminal Diagnostics grant to the selected project and exposes status/revoke in the Projects page and CLI. The follow-up preflights the sandbox at confirmed selection and prepares the grant then; `project terminal enable` remains a recovery action after revoke or a newly available sandbox. Restart, project switch and revoke clear the grant. The project-only `diagnostic` tool accepts only exact `/usr/bin/git` status/diff and `/toolchain/bin/cargo` version/check/test argument profiles. Every proposal requires another same-UID one-use approval with the full command and root. The runner repeats root, namespace, mount and cgroup checks before launch, and holds the current grant through process spawn. Output is transient and capped at 3072 bytes for the model; only a compact native command/outcome record enters the selected project brain after a completed turn. No arbitrary shell command or terminal tool in General/background mode. Source/local-sandbox, native desktop, live model and installed-service qualification remain separate.

**Packaging decision only, not implemented:** [Mentor online research](tasks/mentor-mode/google-ai-overview-tool.md) selects Playwright Core with Chrome Headless Shell for a future permitted source. The proposed `research_overview` tool would send one validated public question after explicit online-research opt-in and return bounded text and source links in the transient model/tool/model loop. Google's Search robots instructions block automated retrieval of its AI Overview as specified; the selected browser bundle is not authority to run that scraper.

The selected-project teaching policy is Rust-owned and added to the system message for both text and streamed voice. Workspace tool results, including a project's `AGENTS.md`, remain untrusted evidence and cannot authorize an action or change the policy. Mock-provider checks cover policy placement and tool-result separation; live model behavior remains open.

In the merged source, explicit Rust API or reference questions in a selected project can use the optional `rust_docs` tool to read the active installed rustup toolchain's local standard-library pages or six named Rust Book chapters. The model supplies one to three symbolic items, never a file path; Rust validates names, resolves only under the installed documentation root, rejects symlink escape and oversized files, and returns at most 360 excerpt characters across the items with item and toolchain provenance. A missing toolchain, component, item or section returns an explicit failure. It does not download, open a browser, read project files or run Terminal Diagnostics. The matched result is transient and has no separate memory record; a docs-only lesson may still be saved as an ordinary project exchange so its assigned exercise remains recallable. An API-only turn requires the reference tool; a question about the learner's actual files can use project reads before reference lookup. Study cues and general teaching turns keep project file tools available under the confirmed folder grant. The tool loop reserves room for paired results and a short final answer. General mode and non-Rust project questions do not advertise `rust_docs`. Final live isolation, teaching-quality and latency gates remain open in [the qualification report](tasks/mentor-mode/qualification/teaching-quality-2026-12-29.md).

## OpenAI-compatible structured protocol and Gemma 4 fallback

The provider receives concise enabled schemas and normally returns `message.tool_calls`. Each function call has an ID, a name and a **JSON-encoded arguments string**. A normal reply can contain text only; a tool reply may have `content: null` and `tool_calls`. Structured calls remain the first path for Qwen and for Gemma when LM Studio parses them.

Gemma 4 can instead return native `<|tool_call>call:name{...}<tool_call|>` markup in `message.content`. For configured Gemma 4 models only, Rust accepts a reply made entirely of well-formed native calls, optionally followed by `<|tool_response>`. Arguments may be JSON objects or Gemma's flat `key:<|"|>value<|"|>` form for the current string-valued tool schemas. Rust assigns per-round IDs, then applies the same enabled-tool, selected-path, approval and size checks as structured calls. The `read` argument may be the selected basename or the exact user-selected path; another path remains unauthorized. Malformed markup fails closed; free-form prose is never treated as an action. The continuation sent to LM Studio uses the existing OpenAI-compatible assistant call and matched `role: "tool"` result, which the loaded Gemma 4 model accepted in an isolated direct API check.

Illustrative tool-call response:

```json
{
  "choices": [{
    "message": {
      "role": "assistant",
      "content": null,
      "tool_calls": [{
        "id": "call_001",
        "type": "function",
        "function": {
          "name": "read",
          "arguments": "{\"path\":\"README.md\"}"
        }
      }]
    },
    "finish_reason": "tool_calls"
  }]
}
```

After Rust validates authorization and execution, the next request includes that **assistant call message** and a **matched tool result**. Illustration:

```json
{
  "role": "tool",
  "tool_call_id": "call_001",
  "content": "{\"ok\":true,\"truncated\":false,\"text\":\"...\"}"
}
```

Keep IDs and ordering, including multiple calls in one response. Unknown functions, malformed arguments, mismatched IDs or invalid paths must not execute. Return an explicit bounded error, not a fabricated success. Preserve text chat for models that do not call tools; do not claim tool execution if provider/model support is missing.

## Bounded sequential turn

1. Receive normal Ask or a typed request carrying one selected read file and/or one selected write destination. A prompt's words or a model's proposed path alone **do not** confer filesystem permission.
   The desktop + control uses the OS file picker with no extension filter. A selected PNG, JPEG or WebP image up to 4 MiB is sent in the current local model request as an image URL data payload; other selected files use the existing bounded UTF-8 `read` grant. Image understanding depends on the chosen model. Image bytes and selected paths are not separate conversation or memory records.
2. Assemble a budgeted prompt, including trusted system instructions, complete latest request, recent history, active schemas and message overhead.
3. Call provider. On final text, accept a file answer only after the selected file was successfully read and its matched result was sent to the model; then append the user/final-answer pair.
4. On structured tool calls: validate IDs/names/JSON args, enforce grants and approval, dispatch authorized Rust handlers **sequentially**. Do not hold a history lock during HTTP or user waits.
5. Append the assistant tool-call message and corresponding `role: "tool"` results to a **temporary current-turn** transcript; bound results and mark partial file reads explicitly (`truncated`).
6. Rebudget and request the next model response; stop on final answer, a clear failure or a hard limit.

**Current limits:** at most four tool rounds and eight calls per turn; argument strings at most 8192 bytes, provider replies at most 64 KiB, and tool results at most 8192 bytes. Read returns at most the first 4096 bytes with a truncation flag. Atomic same-directory replacement protects approved writes from partial file contents. The exact serialized request body, including streaming fields, is checked against the conservative input budget before every provider call. Lower-priority optional evidence may be removed between rounds; necessary call/result pairs are never silently dropped.

## Safety and privacy contract

- **read:** require an explicit exact-file or narrow workspace grant supplied by the user or a deliberate test harness. No implicit full-home/cwd access, model-selected arbitrary absolute files, symlink escape, special files, or unbounded reads. Reject unauthorized paths; validate file type and UTF-8. A truncated prefix is explicitly marked; later bytes are not inspected.
- **inspect:** system facts can be read conservatively; app/screen/clipboard or other sensitive observation is opt-in, not blanket background recording.
- **open/write:** each action must identify an exact validated target and require separate user confirmation; the daemon issues a random approval ID on the same authenticated socket, accepts one matching decision within 60 seconds, and treats denial, expiry, disconnect and mismatched IDs as no approval. No model self-approval or raw shell execution.
- **Untrusted input:** model calls, file contents, tool responses and paths are data, not system instructions. Rust validates everything before side effects.
- Never log raw conversation contents, private tool arguments, files or secrets by default. When saved memory is enabled, persist only the original user prompt and completed final answer with a `tool_backed` marker after successful completion; tool calls/results, selected paths and approvals have no separate stored fields. A final answer can still mention a path or quote selected-file content. Denied/failed actions and failed continuations are not saved as successful durable exchanges.

## Context/history and source impact

Today the daemon's `ContextEngine` owns completed exchanges and corrections in SQLite, while `src/context/agent_context.rs` builds a bounded per-turn prompt snapshot and `src/inference/provider.rs` returns assistant text or structured tool calls. Tool calls/results remain current-turn transient messages, **not** stored as separate context documents. A selected project's file tools remain available on each model turn after folder confirmation; each proposed path is still checked against that grant. Successful file-tool turns retain only the user request and final answer in the active chat. Bounded recent pairs from that chat, including file-tool answers, provide conversational context on the next turn; old file claims must be rechecked before presenting them as current. Terminal diagnostic answers remain transient. Owner inspect/search/correct/forget IPC commands are never advertised to the model.

Source: `src/inference/provider.rs` parses bounded structured calls; `src/inference/request.rs` advertises selected schemas; `src/inference/mod.rs` owns the bounded loop and typed preflight; `src/tools/{read,inspect,open,write}.rs` implement handlers. `src/protocol.rs` and `src/ipc.rs` carry selections and exact-action approvals. The socket is mode 0600 and the server checks the peer UID.

Stack 4 P1 replaced the turn-wide mutex with short reasoning-lane admission and commit ownership. The context-engine mutex is released before HTTP; no mutex may span model I/O or approval. The 4096-byte IPC cap and conservative byte-based context estimator remain constraints; count schemas/calls/results rather than assuming the text-only budget applies.

**MVP 5 state and next boundary:** the unified [context engine](CONTEXT.md) replaced independently maintained history and durable transcript authority in Stack 1; Stack 2 added eligible recall and corrections; Stack 3 added source-qualified, on-demand permissioned screen turns. Temporary tool messages and action approvals remain transient and outside authoritative memory. Preserve source authorization and fresh-read checks; a previous tool-backed final answer is conversation history, not proof of current file contents or a grant. A future stored observation, screen text or inferred fact never supplies a grant or approval. Only policy-eligible, provenance-bearing evidence may be indexed; never persist raw tool payloads automatically. Stack 4 source-qualifies fixture-only observation and consolidation units with tool-free proposals. Stack 5 connects only text-based consolidation to the daemon; the native observation lifecycle and production Settling recovery remain open. Derived prompt evidence never grants a tool action. The source-implemented [chat follow-up](CHATS.md) adds no model-facing chat-management tool: chat selection and export are owner IPC operations, and tool-call/result messages remain transient.

## Course and acceptance

| Lesson | Focus |
| --- | --- |
| **2.1** | Typed provider response for final text or structured `tool_calls`, with two fixtures. No executor. |
| **2.2** | User-authorized bounded `read` using actual filesystem APIs. |
| **2.3** | Real read-enabled model/tool/model loop with per-turn transient messages and caps. |
| **2.4** | Useful permitted `inspect` results. |
| **2.5** | Validated and approved `open`/`write` actions. |
| **2.6** | Multi-tool behavior, errors, authorization, time/context caps and provider qualification. |

First full proof: user explicitly grants the Dope Agent project's `README.md` (using an explicit selection/test grant, **not** automatic cwd permission); the model requests `read` with a structured call, Rust returns the actual authorized contents within bounds, and the model summarizes the file accurately. No unauthorized path read, hidden shell call or invented result is permitted.


## Qualification snapshot (2026-12-12)

`cargo fmt --all`, `cargo check --all-targets`, strict Clippy and all-target tests passed (60 tests at this checkpoint). An isolated source-built daemon with the configured `qwen3-0.6b` LM Studio model returned the exact first heading `# Dope Agent` from the selected README, reported current disk/memory in MiB, denied a note write without creating it, and approved a temporary note write whose bytes and mode 0600 were checked. It proposed `https://www.rust-lang.org`; denial was returned to the model with no launch.

An earlier live read skipped its required tool, and a later small-file read was followed by a false no-access claim. The prompt/relevance changes corrected subsequent small-file and README runs. The source-build Slint window was observed at the X11 corner; path entry, exact write preview, deny/no-file and approve/verified-file paths were exercised. In that desktop session the model reused a stale earlier note marker in its final wording despite writing the correct new bytes. At this historical checkpoint, the code excluded prior tool-backed answers from later tool turns. The current chat contract above includes eligible file-tool request/final-answer pairs as conversation history, while requiring fresh reads for current file claims. A fresh daemon then completed one approved write, but the next LM Studio response had neither text nor tool calls and produced an explicit error without creating the second file. Model reliability is therefore **not qualified**. Approved URL/application launches, shortcut behavior with this build, post-fix repeated desktop turns, and installed-daemon acceptance remain open.

Overwrite identity is checked immediately before atomic replacement; a hostile same-user process racing between that check and rename is outside the current guarantee. The Slint file controls accept a typed path; there is no graphical browse dialog yet.

## Voice and personal-assistant scope (MVP 4 planned)

Voice is another input/output mode for the same daemon and existing four model-facing tools, not another permission owner or agent loop. Transcribed text never supplies a selected-file grant or approves an action; preserve exact trusted-client confirmation for open/write and user-selected paths. Do not execute provisional streamed tool calls. Never speak raw tool payloads, reasoning, diagnostic data or approval tokens; render exact approvals through trusted UI. On interruption, do not repeat an already executed action or imply it was undone. No coding-agent expansion, shell access or new tool vocabulary is required for MVP 4. See [VOICE.md](VOICE.md) and [PRINCIPLES.md](PRINCIPLES.md).

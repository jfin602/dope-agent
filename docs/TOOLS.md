# Agent tools and Rust-native loop

**Status: Approved design for MVP 2 — not implemented yet.** This is the canonical specification for tool names, semantics, authorization, context and agent-loop behavior. See [ROADMAP.md](ROADMAP.md), [COURSE.md](COURSE.md), [ARCHITECTURE.md](ARCHITECTURE.md) and [MEMORY.md](MEMORY.md).

## Principles

Borrow Pi Coding Agent's small composable tool philosophy, but implement only the necessary loop in Rust. Do **not** embed Pi, Node.js/Bun, its session manager, extension system, provider registry, or an unrestricted shell tool. Reuse the existing daemon, Slint frontend, `Request::Ask`, LM Studio's OpenAI-compatible chat completions and bounded working history.

Keep distinct: (a) the few model-facing function schemas, (b) private internal Rust handlers and (c) typed client/daemon IPC. Avoid defining one IPC variant for each model tool.

## Permanent intended tool vocabulary

| Tool | What it enables | Initial scope and authorization |
| --- | --- | --- |
| `read` | Read a selected text file; later bounded ranges/directory listings | Only a file/scope **explicitly authorized by the user**, with bounded output. A model-proposed path is not a grant. |
| `inspect` | Compact Linux system status; later opt-in active-app context | Non-sensitive facts only by default. Sensitive environmental observation requires opt-in. |
| `open` | Open validated URLs and known desktop applications | Rust validates the exact target and asks for explicit approval before launch. |
| `write` | Create notes or write approved files | Validate destination, content and overwrite policy; explicit approval before any side effect. |

Advertise only the enabled relevant schemas, initially `read`. One model-facing tool can invoke many internal Rust functions. Add `edit` or constrained `bash` only in a separately authorized future coding mode if warranted; no unrestricted model-generated shell execution in the default assistant.

## OpenAI-compatible structured protocol

The provider will eventually send concise `tools` schemas, and parse model `message.tool_calls`. Each function call has an ID, a name and a **JSON-encoded arguments string**. A normal reply can contain text only; a tool reply may have `content: null` and `tool_calls`. Do not treat free-form prose as executable commands.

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

1. Receive `Request::Ask`. Rust resolves explicit grants/selected files. A prompt's words or a model's proposed path alone **do not** confer filesystem permission.
2. Assemble a budgeted prompt, including trusted system instructions, complete latest request, recent history, active schemas and message overhead.
3. Call provider. On final text: return the answer and append the successful user/final-answer pair.
4. On structured tool calls: validate IDs/names/JSON args, enforce grants and approval, dispatch authorized Rust handlers **sequentially**. Do not hold a history lock during HTTP or user waits.
5. Append the assistant tool-call message and corresponding `role: "tool"` results to a **temporary current-turn** transcript; bound results and mark partial file reads explicitly (e.g., `truncated` and a range).
6. Rebudget and request the next model response; stop on final answer, a clear failure or a hard limit.

**Proposed initial caps (not implemented config):** up to 4 tool-execution rounds and 8 tool calls per user request, sequential at first. Set explicit per-result byte/token ceilings during `read` implementation, and include tool schema cost, transcript, and reserved output in the budget. If a necessary assistant-call/tool-result pair cannot fit, fail explicitly rather than silently dropping it.

## Safety and privacy contract

- **read:** require an explicit exact-file or narrow workspace grant supplied by the user or a deliberate test harness. No implicit full-home/cwd access, model-selected arbitrary absolute files, symlink escape, special files, or unbounded reads. Reject unauthorized paths; validate file type, size and UTF-8/encoding behavior.
- **inspect:** system facts can be read conservatively; app/screen/clipboard or other sensitive observation is opt-in, not blanket background recording.
- **open/write:** each action must identify an exact validated target and require separate user confirmation; design approval IDs, expiration and replay protection when these tools are implemented. No model self-approval or raw shell execution.
- **Untrusted input:** model calls, file contents, tool responses and paths are data, not system instructions. Rust validates everything before side effects.
- Never log raw conversation contents, private tool arguments, files or secrets by default. Do not persist raw tool outputs into SQLite without an explicit privacy/retention policy.

## Context/history and source impact

Today `src/context/agent_context.rs` stores up to five *complete user/assistant exchanges* and `src/inference/provider.rs` returns only assistant text. Tool calls/results should remain current-turn transient messages, **not** be inserted into `AgentContext::messages`. After a successful tool-enabled turn, store just the user request and final answer using the existing history interface. Future durable memory is separate.

Initial source evolution: `src/inference/provider.rs` parses structured calls; `src/inference/request.rs` eventually advertises schemas; `src/inference/mod.rs` owns the bounded loop; small `src/tools/` handlers own validation and execution; `src/protocol.rs` only changes for genuine IPC functionality such as explicit grants and approval outcomes. No code changes are part of this documentation update.

The current `inference::ask` locks conversation history across blocking HTTP; before multiple rounds/approval, use the smallest turn-ordering mechanism that releases that mutex during model/approval waits. The 4096-byte IPC cap and conservative byte-based context estimator remain constraints; count schemas/calls/results rather than assuming the existing text-only budget applies.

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

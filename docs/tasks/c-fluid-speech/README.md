# Fluid response correction stack

Status: **WAITING — prompts only**, 2026-12-16. These prompts address a local Gemma 4 voice turn that waited through a long generation and ended with `Model reached its output token limit before finishing`. The supplied LM Studio log showed `max_tokens: 512`, only the `open` tool enabled for “Can you open files? What tools are available to you?”, no `reasoning_effort` override on that tool-bearing request, and 512 generated tokens in about 27 seconds. The log does **not** show the generated reasoning or prove that a larger budget will complete. Existing [P4 evidence](../mvp4/qualification/P4-streaming-and-phrases.md) includes default-reasoning `length` failures at 512 and 800 tokens.

## Desired behavior

One submitted Ask gets an immediate, clearly temporary acknowledgement; Dope continues the same ordered turn, shows only verified progress, and returns exactly one completed final answer or a useful failure. Voice may speak the acknowledgement through its selected local TTS path, but must not speak reasoning, tool arguments, or an unverified final answer. Keep reasoning available for accuracy and measure its budget rather than assuming it fits. A failed generation never becomes a completed exchange or replays a side effect.

| Order | Prompt | Deliverable | Gate |
| --- | --- | --- | --- |
| 1 | [F1 — Capability routing](01-capability-routing.md) | Correct `open` relevance and truthful capability answers | Original question cannot propose the wrong tool or imply file access without a selection |
| 2 | [F2 — Immediate acknowledgement](02-acknowledgement-and-progress.md) | Temporary text/voice acknowledgement and verified progress | Acknowledgement is prompt, cancellable, and never stored as a final answer |
| 3 | [F3 — Reasoning and recovery](03-reasoning-and-recovery.md) | Measured reasoning budget and one safe bounded recovery path | A `length` ending either completes safely on retry or reports an explicit failure |
| 4 | [F4 — Integration qualification](04-integration-qualification.md) | Cross-layer tests and isolated real-model evidence | The original failure is reproduced or resolved with honest evidence tiers |
| 5 | [F5 — Orchestrate F1–F4](05-orchestrator.md) | Run the four prompts in order, locally committing each passed boundary | Stop at the first failed gate or unsafe commit boundary |

Run F1–F4 **one at a time** when separately invoked. F5 is an alternative single invocation that authorizes those four tasks and local boundary commits in sequence. Creating these files authorizes neither execution nor a commit. Read `AGENTS.md`, `docs/PRINCIPLES.md`, `docs/VOICE.md`, `docs/TOOLS.md`, `docs/CONFIG.md`, current source, git status, and preceding receipts before each step. Preserve existing owner edits and historical P4/P7/C7 evidence. No installed-service change, physical microphone/speaker use, deployment, push, model download, provider substitution, or course-checkpoint advance is authorized by this stack.

Keep the existing Rust/Slint daemon, one ordered Ask, text fallback, bounded tools and one-use approvals, exact-turn cancellation/settlement, opt-in memory, and transient raw audio. Use focused fixtures and isolated HOME/XDG state. `cargo fmt --all -- --check` is safe before any formatting; `make verify` formats files, so inspect the dirty tree first and format deliberately. Record commands, counts, source identity, evidence tier, and PASS/PARTIAL/BLOCKED/FAIL in `qualification/FN-*.md`. Source tests cannot prove real-model completion, spoken timing, or physical audio behavior.

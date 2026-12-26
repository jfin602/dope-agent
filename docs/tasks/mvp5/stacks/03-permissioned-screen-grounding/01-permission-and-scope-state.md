# S3-P1 — permission and scope state

Status: prepared, not executed. The [whole-stack orchestrator](ORCHESTRATOR.md) authorizes this and later Stack 3 source boundaries when invoked.

## Prompt

Read the [Stack 3 index](README.md), Stack 2 P6 receipt, `docs/CONTEXT.md`, `docs/MEMORY.md`, `docs/CONFIG.md`, `docs/TOOLS.md`, `docs/VOICE.md` and source. Inspect `src/config.rs` (Ctrl+F `struct AgentConfig`), `src/protocol.rs` (Ctrl+F `pub enum Request`), `src/ipc.rs` (Ctrl+F `Request::MemoryDelete`) and `src/inference/mod.rs` (Ctrl+F `fn ask_selected_inner`). Define one daemon-owned observation policy with **off on every startup**, explicit same-user grant, selected window/display scope, app exclusions, pause/revoke and monotonic permission epoch. A future interpretation-storage permission is separate, defaults off and grants no write in Stack 3. Keep current memory opt-in independent. A config preference may describe requested scope, but cannot silently grant runtime capture or serve as the revocation signal.

Model grant as a typed state transition with bounded identifiers, clear invalid/unsupported-scope errors and an observable effective status. Snapshot permission/epoch for a turn; revalidate before capture, before provider send and before accepting a result. Revocation or scope change invalidates old work and clears pending frame ownership. Reserve distinct daemon status for permission armed, capture in progress and image sending; never equate grant with an actual capture. Do not use a model response, screen text or client-side state as authorization. Private Ask cannot attach a normal observation frame in this stack. No X11 capture, model request or new memory document is in P1.

## Acceptance and boundary

Focused state/IPC fixtures cover startup off, grant, pause, resume only by explicit action, revoke, scope change, exclusion change, epoch monotonicity, stale turn rejection, invalid IDs, wrong-user IPC and independent storage permission. Disabled policy admits zero capture attempts in a fake counter. Restart returns off even if a configuration preference remains; memory enabled/disabled behavior stays unchanged. Describe what a display grant can and cannot enforce; no claim of secret detection. Use only disposable state and source checks.

Write `docs/tasks/mvp5/qualification/stack-03-p01.md` with exact checks and limitations. Commit only this boundary as `MVP5 S3 P1: add observation permission state`. Stop on a permission bypass; otherwise continue to P2.

# 06 — Trusted project teaching behavior

## Objective and visible outcome
A selected project receives learner-first explanations, hints, small exercises and review of the learner's own attempt in both text and voice. General mode keeps its assistant behavior. No files are silently edited and no lesson is marked complete merely because code exists.

## Read and verify
Read root [AGENTS.md](../../../AGENTS.md), [MENTOR.md](../../MENTOR.md), [PROJECTS.md](../../PROJECTS.md), [PRINCIPLES.md](../../PRINCIPLES.md), [COURSE.md](../../COURSE.md), [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [TOOLS.md](../../TOOLS.md), [VOICE.md](../../VOICE.md), [03](03-mentor-routing-and-memory.md), [05](05-workspace-read-grants.md) and [stack README](README.md). Inspect real prompt assembly, budget, model/tool loop and streaming paths in `src/inference/` and `src/context/`. Verify accepted 03/05; do not infer MVP 5 or project reads from docs alone.

## Scope, exclusions and behavior
- Derive Mentor solely from trusted selected `BrainId::Project`. Add a compact Rust-owned instruction layer after system policy and before untrusted workspace evidence; do not accept project README/AGENTS as new authority. The instruction guides with concepts, hints, one achievable exercise, actual file/function pointers and observable checks. An explicit user request for a full solution can be honored, but no automatic source write or terminal action follows.
- Use the selected project engine's bounded snapshot and permissioned source evidence only. General/A/B facts, hints and grants never enter another prompt. Preserve full latest user request, model token headroom, bounded tool rounds and transient tool results. Voice and text use the same brain and teaching policy; spoken output stays concise without losing necessary uncertainty.
- Distinguish user statements, file evidence, compiler output and model inference. Only user-confirmed or tool-verified progress can enter durable learning state; Task 09 owns those records and controls. Do not advance the current MVP 4.1 learner checkpoint or historical gates.
- Do not change normal-mode tools, enable terminal, capture screen or introduce a separate model/runtime.

## Tests and acceptance
Use a recording mock provider to assert trusted instruction placement, selected-brain content only, no instruction override by malicious project text, absent grant denial, bounded prompt, General behavior unchanged and voice/text equivalence. Use a tiny fixture with a real compiler diagnostic for a source-build review if available; record the actual command and result. A live local-model teaching conversation is a distinct gate and cannot be inferred from prompt assertions. No claim of saved mastery before Task 09.

## Ownership, documentation and commit
One writer owns prompt assembly in `src/inference/` and its tests after 05; avoid concurrent terminal integration edits. Explain policy/evidence layering for maintainers. Update [MENTOR.md](../../MENTOR.md), [COURSE.md](../../COURSE.md), [TOOLS.md](../../TOOLS.md) and README only for observed status. Commit as `mentor 06: add selected-project teaching policy` with source receipt and explicit live gate status.

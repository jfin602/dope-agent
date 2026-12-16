# F5 orchestration progress

Invocation date: 2026-12-16. Starting HEAD: `be28b50d47b3a847b1526cb4387973b73793da50`.

F5 authorizes F1 through F4 and one local commit per passing gate. No push, deployment, installed changes, physical audio, model download, provider substitution, or course advancement is authorized.

## Starting owner state

Index was empty. Exact `git status --porcelain=v1 -uall` before edits (19 modified, 8 untracked paths):

```text
 M README.md
 M docs/ARCHITECTURE.md
 M docs/CONFIG.md
 M docs/COURSE.md
 M docs/ROADMAP.md
 M docs/VOICE.md
 M src/context/agent_context.rs
 M src/desktop/activation.rs
 M src/desktop/hotkey.rs
 M src/desktop/mod.rs
 M src/desktop/settings.rs
 M src/inference/mod.rs
 M src/inference/request.rs
 M src/inference/stream.rs
 M src/main.rs
 M src/moonshine.rs
 M src/voice_capture.rs
 M src/voice_phrases.rs
 M ui/assistant.slint
?? docs/tasks/c-fluid-speech/01-capability-routing.md
?? docs/tasks/c-fluid-speech/02-acknowledgement-and-progress.md
?? docs/tasks/c-fluid-speech/03-reasoning-and-recovery.md
?? docs/tasks/c-fluid-speech/04-integration-qualification.md
?? docs/tasks/c-fluid-speech/05-orchestrator.md
?? docs/tasks/c-fluid-speech/README.md
?? docs/tasks/c-managed-tts/qualification/C7-installed-qualification.md
?? src/voice_audio.rs
```

The pre-existing prompt files and C7 receipt remain owner-owned and are excluded from boundary commits. Starting files, a binary Git diff, and SHA-256 manifest are retained at `/tmp/dope-f5-bjbl61e9/`. The initial format check and `make verify` passed: 147 passed, 0 failed, 5 ignored, eight example targets with zero tests. These checks preceded implementation and used no physical audio.

## Boundaries

| Boundary | Result | Local SHA |
| --- | --- | --- |
| F1 | PASS; working source and isolated commit-candidate checks | — |
| F2 | Not started | — |
| F3 | Not started | — |
| F4 | Not started | — |

## Commit separation

F1 modifies only task-owned portions of `src/inference/mod.rs` and `src/inference/request.rs`, plus new qualification records. An isolated HEAD export contains only those task changes. Comparing the candidate to the working tree reproduces exactly the original owner additions and deletions; all other original files retain their starting SHA-256. No owner file is staged wholesale. A first bookkeeping script rejected an insertion while trying to invert a diff; it changed no index/worktree content. The replacement check compares actual added/deleted lines and exact file hashes. Logs and the candidate remain in the evidence directory.

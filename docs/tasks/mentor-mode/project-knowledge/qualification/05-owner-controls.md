# Boundary 05 — project knowledge visibility and owner controls

Date: 2026-12-31. Base: `0e24146` on the isolated `codex/project-knowledge-run` worktree. Head: the `project knowledge 05` commit containing this receipt. The owner checkout, installed service, real profile and project databases were not changed.

## Implemented source behavior

- The selected Projects page shows the confirmed project title and root, terminal readiness, bounded documentation map counts and paths, refresh phase/error, and up to six current source-backed fact previews. Each preview carries its uncertainty/owner attribution, stored time and source path, observation age and fingerprint. A button queues one more bounded refresh generation. General mode clears these fields.
- The selected Memory page remains the full inspect/correct/forget view. Its row and detail show source lineage; owner corrections retain their higher authority and citation. The page and its provenance detail now fit above the composer in a 420 px native window. Project knowledge status and Memory reads recheck current source bytes before presenting facts. A stale project/epoch is rejected by the daemon and ignored by the UI.
- `project docs`, `project knowledge` and `project refresh` are scoped CLI operations. Project deletion now requires the record revision shown by inspect/list, in addition to the selected brain/epoch and one-use approval. A delayed approval rechecks that revision under the engine lock.
- Forgetting one source-derived fact removes it without re-learning from the unchanged, already processed source. Forgetting an active complete source removes only its dependent facts/corrections and retains a fingerprinted source marker so the same file cannot silently re-create them after restart. Memory labels this retained metadata; a changed document can be learned as a new revision. An unavailable or superseded source still follows normal subtree deletion. No raw documentation body is added to owner IPC previews or logs.

## Evidence

- `make verify` with isolated `/dev/shm` target, two jobs and zero dev/test debug info: formatting, all-target check, strict Clippy and all-target tests passed; **395 passed, 0 failed, 8 ignored**. `git diff --check` passed. A first gate attempt stopped on a borrow error in the new fixture test; that test was corrected before the passing gate.
- Focused source fixtures cover a source forget, unchanged-source suppression, changed-source renewal and stale revision rejection. IPC fixtures cover scoped status/refresh, A-to-B stale requests, and a rejected deletion with the wrong revision before the correct revision succeeds.
- A disposable source-built daemon and CLI used `/tmp/dope-project-knowledge-ui.yvoEwZ` as HOME/runtime, a separate registered project and a deliberately unreachable model endpoint. The CLI created and selected a long-title fixture project with its own confirmation, reported one mapped README, showed refresh status and queued a new generation. The daemon restarted in General before explicit re-selection. No model request or physical device was used.
- A source-built Slint client under Xvfb displayed the long project header, documentation counts, refresh state, fact-empty state and terminal status. A native click opened the selected Memory page; source metadata appeared with provenance after the layout fix. Screenshots were inspected at `projects-fixed.png` and `memory-layered.png` in that disposable fixture directory. This tests rendering and navigation, not live-model fact quality or owner-installed behavior.

## Limits

Native fact correction/forget with a model-produced fact was not exercised; source and IPC fixtures cover those rules. A retained source fingerprint is intentional suppression metadata and is not secure deletion; backups or filesystem remnants may persist. A file may change immediately after a freshness check; the next status/Ask detects it. The configured model was not loaded, and no production latency, physical voice/screen or installed-service claim is made. The existing 8 ignored tests remain unqualified.

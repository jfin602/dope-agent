# Chats 07 — integrated qualification

Status: **PARTIAL overall; source/fixture PASS, Idea Miner parser PASS, disposable Xvfb UI PARTIAL**, 2026-12-31. Base: `00bc3b8` on `codex/chats-transcripts`; head: the `chats 07: qualify transcripts and context controls` commit containing this receipt. Source schema: v14. No tracked source in the main checkout or owner profile data was changed; builds reused the shared target directory.

## Ordered source boundaries

| Boundary | Commit | Accepted evidence |
| --- | --- | --- |
| 01 schema and migration | `bad0a23` | Disposable supported-schema upgrades and rollback; 420 passed/9 ignored |
| 02 turn routing | `c46fd25` | Chat/brain admission, keyed retry and settled switch; 426 passed/9 ignored |
| 03 context selection | `7fd44db` | Fake-provider same-chat, memory choice and one-request reference; 428 passed/9 ignored |
| 04 lifecycle | `2a68a5d` | Visible full-capacity gap, delete invalidation and private RAM chats; 434 passed/9 ignored |
| 05 owner controls | `0bae84d` | Typed CLI/Slint controls and limited disposable Xvfb clicks; 436 passed/9 ignored |
| 06 Markdown export | `ece5d7f` | Exact preview/save, safe file targets and Idea Miner parser; 442 passed/9 ignored |
| 07 integrated review | this commit | Corrected export layout and control-character frame bound; final gate below |

Each boundary has its own receipt in this directory. Earlier receipt counts describe their own commits, not the final tree.

## Integrated evidence matrix

| Area | Exercised result | Tier/status |
| --- | --- | --- |
| Migration and restart | Supported legacy General/project fixtures preserve surviving IDs, payloads, edges and Earlier conversation membership; injected late failures roll back; unknown/corrupt stores reject. Same-file reopen is idempotent. Disabled General uses `:memory:` without a database, and a project requires explicit reselection/authorization. Previously pruned history cannot be recovered. | Source/fixture PASS |
| Context and isolation | Actual IPC text Ask and streamed finalized-voice Ask against a fake provider captured A→B→A prompts, same-brain memory on/off, a one-request other-chat reference followed by its absence, complete latest request and budget exclusions. General/project A/project B use separate engines. Tool-backed old answers are excluded from tool-enabled recall; private multi-turn content disappears on close and never enters normal prompts. | Fake-provider/source PASS |
| Concurrency and deletion | Stream, exact approval, cancellation and uncertain `Settling` fixtures hold chat selection until safe settlement; stale clients and keyed retries cannot retarget a later chat. Delete/forget invalidates dependent FTS, facts and queued maintenance; private data is absent from durable rows/indexes in fixtures. | Source/fixture PASS |
| Lifecycle and export | Rename, search, archive, clear, delete, retention-full unsaved gap, exact export bytes, no-overwrite/private atomic file save, changed/deleted-source rejection, and external-file survival after chat delete passed. A v14 source fix makes selected/omitted/gap exports visibly partial. A 07 fix displays control characters as escapes and limits preview chunks to 512 bytes so worst-case JSON escaping stays under the 4096-byte IPC frame. | Source/fixture PASS |
| Idea Miner | Direct import of local `public/core.mjs` parsed an IPC-saved disposable fixture. `sourceLines`, `speakersFor`, `planExcerpts(lines, 1000)` and `validateResponse` resolved `raw/fixture.md` User L22 and Assistant L25 with no issues; injected `> ## Assistant` remained User. | Parser compatibility PASS; extraction quality OPEN |
| Slint native | Source-built daemon/client with disposable HOME, private runtime and `DOPE_MEMORY_ENABLED=false` under Xvfb showed the selected chat, accessible Export action, exact preview text, completeness/omission status and Save enablement. The export action was moved into the visible selected-chat row after the first screenshot showed it below the 600 px window edge. The headless file picker did not complete a usable native Save interaction. | Disposable Xvfb PARTIAL; physical Cinnamon OPEN |
| CLI native | Source-built disposable daemon returned `chat status`, exact empty-chat `export-preview`, and an interactive `export-save` after `yes`. Saved file was 476 bytes, mode 0600, with SHA-256 `6965cc8a35606e3b1647e998b283b300b9ac34273d62537a538c875b419e36c7`, matching the daemon response. A nonexistent selected turn failed. | Disposable CLI PASS |
| Live and installed | No configured loaded-model answer/extraction run, physical microphone/speaker, live screen, disposable package install, owner-profile migration or owner-installed service check was authorized for this run. No product timing/resource figures were measured. | OPEN |

## Final checks and remaining work

- `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target make verify`: rustfmt, all-target check, strict Clippy and **444 passed, 9 ignored**, no failures. Focused export and IPC tests passed. `CARGO_TARGET_DIR=/home/jfin/dev/dope-agent/target cargo build --bin dope-agent` passed. `git diff --check` passed before staging.
- The exact IPC-saved parser fixture and disposable Xvfb/CLI artifacts are under `/tmp`; no Idea Miner project import, project write or extraction was run. The Xvfb daemon/client/display were stopped. The real `~/.config/dope-agent/memory.db` and project brains were not opened; no connection to the installed service or loaded model and no physical audio/screen device use occurred; no deployment or push occurred.
- Full product acceptance remains open for physical Cinnamon export picker and chat controls, exact loaded-model text/voice context and quality, physical voice, a disposable installed package, and separately authorized owner-profile migration and installed-service verification. This receipt does not promote source/fixture or headless UI results into those tiers. The historical learner checkpoint remains MVP 4.1.

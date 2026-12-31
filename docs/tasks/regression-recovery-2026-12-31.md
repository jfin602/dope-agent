# Installed regression recovery — 2026-12-31

This is a read-only code and package inventory plus the acceptance boundary for recovery. It does not qualify an installed behavior, authorize a merge, or change the owner's service, profile or databases. The product contracts are [desktop answer presentation](../ARCHITECTURE.md#desktop-answer-presentation-contract) and [curated context documents](../MEMORY.md#later-idle-consolidation).

## Observed revision gap

| Surface | Read-only evidence | Consequence |
| --- | --- | --- |
| Running daemon and desktop | Both `/proc/1630/exe` and `/proc/2299/exe` resolved to installed `0.1.0-eda16ea6f383/bin/dope-agent`, SHA-256 `7aae30a9909582dc4e65db5f626dc6a4f8e2f523410dcc21963baed9e9b33372`. | The two running processes use the same installed binary. The package version is derived from payload checksums, not a Git commit; it cannot by itself identify source ancestry. |
| `main` | HEAD `fc061a3`; no `answer_display.rs`, styled answer property or project knowledge worker in its source. | Building `main` as-is would omit the separate branch's work. |
| `codex/project-knowledge-run` | Eight commits after `main`, including source-backed documentation discovery, provenance, refresh and owner controls. Its 06 receipt reports source and disposable checks, with live and installed gates open. | These commits have not been merged into `main`. The branch's existing uncommitted edits include a new `src/desktop/answer_display.rs` and Slint answer rendering/speech work; preserve them as owner work. |
| Installed binary content | Read-only string inspection finds project knowledge, documentation refresh and answer speech labels associated with the branch's later work. | The package contains some post-`main` features. String presence cannot prove a working Markdown renderer or identify the exact uncommitted source snapshot used to build it. |

## Remaining functional gap

The committed project branch stores short, uncertain facts linked to documentation revisions. It does **not** store or render logical `PROJECT.md` or `MEMORY.md` documents. In `src/agent.rs::run_maintenance`, the project branch discards the ordinary text consolidation queue and continues after screen activity compaction; General text consolidation exists, but it does not curate a General `MEMORY.md`. The project documentation worker is a separate bounded fact refresh, not the full background curation process. No source here establishes that either curated document runs with Screen monitor off.

The branch's uncommitted desktop code calls `StyledText::from_markdown` and displays it through a Slint `StyledText` widget. Its current unit check compares styled output with plain text. It does not test the running installed popup's headings, lists, code fences, streaming tail or scroll behavior. The reported Markdown regression is therefore open at the installed UI tier, even though some answer-work strings are present in the binary.

## Recovery gate

1. Preserve both dirty worktrees. Identify and commit or otherwise review the branch's uncommitted answer changes in isolation, then compare the resulting release binary with the installed package. Keep the current installed binary available for rollback.
2. Verify structured answers in a source-built Slint window and the installed popup, including streamed and final text, General and project scope, and the unchanged raw answer for IPC/memory/speech. A passing parser test alone is insufficient.
3. Implement and qualify the two logical curated documents under the [memory acceptance gate](../MEMORY.md#later-idle-consolidation). Treat current source-backed facts and General one-off summaries as partial progress only. Prove Screen monitor independence, capacity reporting, freshness, correction/forget, restart and cross-brain isolation with disposable stores before any real-profile migration.
4. Compare source, package and running-process identities after an authorized release/install. Report source, mock, native, live-model and installed results separately. Do not infer success from a merge or package build alone.

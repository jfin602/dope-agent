# 02 — Bounded project documentation map

Date: 2026-12-30. Base: `53f6eeb` (accepted 01). Head: the `project knowledge 02` commit containing this receipt. Worktree: `codex/project-knowledge-run`; the owner checkout and installed app were not changed.

## Delivered source behavior

The selected project's `project docs` request returns only brain/epoch-qualified path, size and coverage metadata. Discovery starts from five named routing pages and follows at most 48 simple local links to architecture, design, setup, convention or overview Markdown files. It admits at most 12 files, 16 KiB per file and 64 KiB of source bytes in five seconds. Automatic paths are ASCII and at most 180 bytes; hidden, generated, vendor and credential-like components are excluded. Existing `openat2` beneath/no-symlink/no-mount resolution handles every candidate. The interactive four-operation/4096-byte workspace tools are unchanged.

The map keeps excerpts only in RAM for later boundaries. No source body appears in its IPC response, SQLite or logs. The read-only scan yields to an interactive request, project switch or terminal revoke through the epoch check. Missing docs return an empty map without blocking selection. No facts or schema changes were added.

## Exact checks and results

Commands used `CARGO_TARGET_DIR=/dev/shm/dope-agent-project-knowledge-target`, two build jobs and zero dev/test debug info.

- `cargo test --offline projects::docs::tests -- --nocapture`: the initial run passed 4 tests for safe links, secret-like and symlink skips, bad UTF-8, byte/file caps, root replacement and cancellation. After adding the missing-doc and nested-mount cases, `make verify` passed all 6 docs tests.
- `cargo test --offline project_doc_map_is_brain_scoped_and_contains_no_source_body -- --nocapture`: 1 passed through IPC for General denial, A/B same-name docs, stale A epoch denial and absence of source bytes in both project databases.
- `cargo test --offline nested_mount_document_is_not_automatically_read -- --nocapture`: 1 passed. A disposable user/mount namespace mounted tmpfs under a fixture root; the mapper read the root README but refused the linked mounted document.
- `make verify`: formatting, all-target check, strict Clippy and all-target tests passed; 379 passed, 0 failed, 8 ignored. `git diff --check` and staged-diff checks are part of commit review.

## Tier and limits

Source/IPC fixture and local namespace mount negative: **PASS for 02**. The Markdown link parser intentionally handles simple `](relative.md)` syntax only; unsupported links count as skipped and do not gain access. The map is generated on demand, not a persisted fact index. Native Slint, live model, physical voice, disposable installed and owner-installed tiers: **OPEN**. Fixture execution times are not product latency. Boundary 03 may now own the schema and stale-source lifecycle.

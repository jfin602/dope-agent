# 02 — Bounded project source map

## Outcome and Rust concept

A selected project exposes a small map of available documentation and authorized source files, and can read a relevant excerpt for a question. Missing sources produce an honest empty/partial map. This slice teaches validated path traversal and bounded iteration: a file name from Markdown or a model is data, never authority to leave the confirmed root.

## Read set and scope

Require accepted [01](01-ready-diagnostics.md). Read [stack README](README.md), [PROJECTS.md](../../../PROJECTS.md), [TOOLS.md](../../../TOOLS.md), [MEMORY.md](../../../MEMORY.md), and current `src/tools/workspace_read.rs` (Ctrl+F `fn open_beneath`), `src/projects/selection.rs` (Ctrl+F `RootGrant`), `src/inference/mod.rs` (Ctrl+F `workspace_read`) and Projects UI. Keep the existing interactive four-operation/4096-byte tool contract intact; a separate docs refresh gets its own explicit, lower-priority cap.

## Discovery and read contract

- Start from named documentation entry points when they exist: root `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, and `docs/README.md` or `docs/index.md`. Follow only a bounded set of local relative Markdown links from those routing pages to architecture, design, setup or conventions docs. Preserve path/size/truncation metadata. Do not recursively crawl the workspace or infer a project from cwd.
- Admit source-code files named by the owner, already read through the project's bounded interactive read path, or referenced by admitted docs, subject to the same root/path/size rules. Favor files that directly support a proposed architecture or behavior claim. Do not treat imports, arbitrary model paths or a repository-wide scan as permission to ingest the rest of the tree.
- All candidate opens use the existing pinned root and descriptor-relative no-follow/no-mount policy. Reject absolute/parent paths, symlinks, magic/proc/device files, directory swaps, invalid UTF-8 and changed root identity. Skip hidden paths, generated/vendor/build output and credential-like names for automatic discovery; interactive authorized reads retain their existing separate contract.
- Bound one refresh to at most 12 files, 16 KiB per file and 64 KiB aggregate, with a clear truncated flag. Cap link/list traversal, elapsed time and work queue size. If a source is longer, record incomplete coverage; do not pretend later bytes were read. No file bytes or model-facing tool transcript enter memory in this boundary.
- Expose the map through a brain/epoch-scoped read-only API and a compact Projects view or CLI status. Show the selected project, source paths and unavailable/truncated state. Refresh only for the active confirmed project, at lower priority than Ask, and cancel on switch/revoke/shutdown.

## Checks and boundary

Use fixture roots with and without docs, linked docs, owner-named and doc-linked source files, long sources, bad UTF-8, secret-like paths, symlinks, mount/swap attempts and A/B overlapping names. Assert exact caps and that an unavailable/missing source does not block normal Ask or project selection. Test cancellation during discovery and no source bytes in SQLite/logs. Native UI and live model remain separate gates. A workspace escape or secret-like automatic read is FAIL.

Document the source map shape and limits, then commit an accepted boundary as `project knowledge 02: map bounded project docs`. Do not add source facts or schema changes here.

# Boundary 03 — source identity and provenance

## Schema choice, recorded before implementation

Use a validated `project_source` kind in the existing `documents` table. Its
JSON payload holds only project ID, confirmed root path/device/inode, eligible
relative path, SHA-256 of a complete bounded file, observed timestamp, size,
truncation and availability. It never holds source text. Existing document IDs
are brain-local, and existing `derived_edges` links a later knowledge record to
the exact source document ID and revision. This reuses the current transactional
forget cascade, evidence eligibility and index rebuild without a second table
or database. Version 11 is a transactional format marker; older valid rows and
their integer IDs remain byte-for-byte unchanged. A truncated document cannot
be an eligible source for durable knowledge.

## Source result

- Base `7a3ffeb`; isolated branch `codex/project-knowledge-run`. Current source
  schema is **11**. Existing v10, v9 and older recognized stores upgrade through
  their established steps, then one atomic v10→v11 marker transaction. No
  historical document row, ID, correction, edge or index is rewritten by that
  last step. Unknown schema and invalid source metadata fail on open.
- Complete files receive SHA-256 fingerprints. Missing and truncated files
  have no eligible fingerprint. A source row has its confirmed project ID,
  root path/device/inode, relative path, size, observed time and availability.
  The validator rejects a source row in General or a different physical
  project's database. No raw Markdown body is stored.
- `sync_project_document` securely reads twice before an atomic source
  revision change. It retires old source and descendant facts together, removes
  their FTS entries, and retains cited stale rows for inspection. Explicit
  forget cascades to dependent facts. Uncited stale metadata is pruned under a
  256-row cap. `commit_project_fact` rechecks source bytes before and during
  its transaction; a queued stale result cannot commit. The producer is wired
  in 04, after selection wording is expanded.
- Project selection rechecks stored sources before publishing a new root,
  including a re-link. Normal and screen-grounded project Ask recheck them
  before building their prompt. A missing, changed, swapped or unreadable
  source retires linked evidence. The project can still be selected if one
  documentation path is unsafe; a changed root itself fails selection.

## Checks and evidence

- Disposable v10 General/A/B stores with exchanges, owner correction and
  derived records retained primary rows, IDs and recall after v11 open. Each
  source fixture used a separate private database; an injected v10 upgrade
  failure left the version and rows unchanged. An invalid source row was
  rejected. Fixture backups were stored beside those disposable databases
  with mode 0600.
- Focused source fixtures passed for unchanged, changed, missing, truncated,
  symlinked and re-linked files; restart persistence; owner-corrected fact
  invalidation and FTS removal; source forget cascade; and queued commit
  rejection. The actual mock-provider project Ask path included a linked fact
  before a source change and excluded it on the next Ask.
- `make verify` with the isolated `/dev/shm` target passed: 388 tests, 0
  failed, 8 ignored; all-target check and strict Clippy passed. `git diff
  --check` passed. Earlier focused and full runs also passed after test
  expectations were advanced from v10 to v11.

## Later authorized install procedure

Before opening a real v10 profile with a new binary, stop the daemon, verify
the exact private database paths and available space, make a mode-0600 copy of
each database and its SQLite sidecars inside an owner-only directory, and
record hashes. Reopen a copy first and compare document IDs, payloads,
corrections and indexes. Only then authorize an installed upgrade and retain
the backup until the owner accepts it. None of these steps touched the owner's
profile or installed service in this source run.

## Open tiers

No model extraction, native Slint, installed service, physical voice/screen or
live exact-model quality was exercised in this boundary. The normal selected
Ask path has source checks, but a filesystem writer can change a file just
after a check; the next Ask detects it. Source-derived facts remain labeled
unverified and are not presented as product-proven knowledge.

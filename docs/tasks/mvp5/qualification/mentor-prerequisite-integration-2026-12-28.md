# MVP 5 source integration for Project Mentor Mode — 2026-12-28

Status: **source PASS for the common context-engine prerequisite; native/live/installed OPEN**. This receipt describes the isolated `codex/mentor-integration` worktree. It does not claim the owner's installed service, real database, microphone, screen or model was exercised.

## Source boundary

- The worktree starts from Mentor Task 07's disabled sandbox runner (`1000cc5`) and merges the isolated MVP 5 Stack 5 candidate (`d00969c`). The owner's `main` checkout was not edited.
- The accepted common `ContextEngine` is the sole completed-turn/recall authority. The former separately mutable `AgentContext` history is retired. General persistent and transient modes use the same schema and request path.
- Schema v9 adds a transactional, exact-schema v1 import. It preserves explicit exchange IDs, tied timestamps, full Unicode request/answer text and tool-backed markers; verifies the copied content and rebuilt FTS before commit. The encoded payload ceiling supports the former 500-row retention limit even when every text byte needs JSON escaping. Unknown or malformed schemas fail closed without modification.
- The v8-to-v9 schema upgrade retains documents, derived indexes and the nonreused ID sequence. The desktop integration keeps the current show-only hotkey, physical key-release latch, delayed acknowledgement, bounded answer-speech queue and independent Pin/Sticky controls.
- New general profiles have saved memory enabled by default, as the owner confirmed on 2026-12-28. An explicit existing `DOPE_MEMORY_ENABLED=false` remains off; observation capture and interpretation storage remain separately permissioned and off.

## Evidence

- `make verify` in the isolated worktree passed formatting, all-target compilation, strict Clippy and **319 passed / 8 ignored** source tests after the delayed-cue and migration additions. The focused engine suite earlier passed **43 / 43**, and the maximum 500-row escaped-payload migration fixture passed separately.
- Fixtures cover v1 restart, ID gaps, tied timestamps, Unicode, tool markers, owner search, delete, next ID, late injected rollback, maximum legacy payloads, v8 row/index/ID preservation and malformed-file rejection. They use temporary or in-memory databases, never the real owner `memory.db`.
- This evidence does not qualify exact-image provider behavior, a native desktop session, physical voice, installed-service restart, resource/latency targets or the live `Settling` recovery gate. Stack 5 remains PARTIAL at those tiers.

## Offline backup and recovery before a real v1 migration

The installation or operator must stop the daemon and verify that no process has the database open before copying a real v1 `memory.db`. Keep a private, owner-only backup outside the active database path, with directory mode `0700` and file mode `0600`, and verify the copy can be opened and passes SQLite integrity checks. If a journal exists, do not copy only the main file while a transaction may still be active. Resume the daemon only after the backup is checked. If startup migration fails, keep the failed original untouched and diagnose it; restore the verified backup only while the daemon is stopped. A backup can retain records later forgotten in the active store and is not cryptographic erasure. No real backup or migration was performed in this source run.

## Next boundary

Project registry creation may reuse the qualified engine constructor and schema. Project selection, workspace grants and Mentor prompt behavior remain disabled until their own task gates pass. MVP 5 live qualification remains a separate open gate.

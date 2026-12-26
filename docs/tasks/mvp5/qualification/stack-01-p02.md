# S1-P2 qualification — fresh context store

Status: source and isolated-fixture PASS. The S1-P1 contract is the baseline. Source base: `be5c4e963c55d8b5759e1843d5c1654ae6d1b65e`; this receipt travels with the S1-P2 commit.

## Scope and setup

Added `src/context/engine.rs` as a separate, as-yet unconnected authority module so the existing daemon remains runnable until S1-P3. Tests use Rust `tempfile` directories and SQLite `:memory:` only. No real agent home, database, model, desktop device, installation or service was opened.

Schema `user_version=5` stores exchange documents with monotonic `AUTOINCREMENT` IDs, relational kind/scope/source/revision/lifecycle/timestamps/tool classification, and a versioned JSON payload. Request limit: 4,096 UTF-8 bytes; answer limit: 32,768 bytes; encoded payload limit: 40,960 bytes; retained exchange limit: 500; initial snapshot limit: 16. The SQLite CHECK constraint rejects malformed or oversized JSON. Bundled SQLite successfully executed `json_valid` and reported `ENABLE_FTS5`; retrieval is not implemented. The default rollback journal is retained.

An existing file is classified through a read-only connection before a read-write open. V1, unsupported, unversioned nonempty, corrupt and unexpected-schema files are rejected. Before any real replacement, the owner must stop the daemon, make and verify a mode-0600 copy under an owner-only directory, record its restore path, and explicitly archive/retire the old file. That operation was not authorized or performed here.

## Commands and results

- `cargo fmt` — PASS.
- `cargo test context::engine` — PASS, 7 tests: reopen and nonreused IDs; maximum and invalid payloads; unchanged synthetic legacy/unknown files; failed retention rollback; unsafe/corrupt/unexpected schema; malformed existing row/symlink; failed schema creation.
- `cargo check` — PASS. The new module is deliberately not yet called by the daemon, so dead-code warnings remain until S1-P3.
- `git diff --check` — PASS.

## Limits and next gate

This is schema/source evidence only. Existing v1 runtime behavior remains active until S1-P3. The tests do not prove real-file retirement, installed behavior or live model/desktop acceptance. S1-P3 must cut over both enabled and disabled normal context to this engine and remove the independent mutable history before this stack can release.

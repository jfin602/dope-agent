# Mentor 05 — confirmed workspace reads source receipt

Date: 2026-12-28. Branch: `codex/mentor-integration`.

## Implemented source boundary

Typed IPC/CLI project selection now displays the exact canonical root and hidden-file disclosure, waits for one-use confirmation, then atomically switches the private brain, epoch and pinned read grant. A denied selection leaves General active. Returning to General revokes the grant and advances the epoch; startup never restores a prior grant. A selected project is never active without a verified directory grant. The Slint Select control remains disabled pending Task 04's complete desktop state transition.

Project-only `workspace_read` and `workspace_list` tools accept bounded relative paths under the pinned descriptor. Linux `openat2` enforces beneath, no symlinks, no magic links and no mount crossing. Selection fails if that resolver is unavailable. Rust rejects absolute paths, dot/traversal components, special files, binary or invalid UTF-8 reads, excessive depth/length and root replacement. Each read returns at most 4096 bytes with truncation signaling. Listings return at most 24 names and one turn allows at most four workspace operations. File results are transient; a turn that uses these tools does not save its answer in the project brain. General's existing exact-file read remains in place.

## Evidence and limits

The focused workspace fixture tests passed for nested/hidden regular files, symlink escapes inside and outside the root, proc link, FIFO, absolute/traversal paths, UTF-8 truncation and root replacement. The typed IPC test passed denied/approved selection, status and General revocation. A mock-provider round trip proved a relative file read reaches the model only after the tool call and leaves no source bytes in durable exchanges. `CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify` completed formatting, all-target check, strict Clippy and 337 passing tests with 8 ignored.

Native desktop selection, physical voice, a real model answer, actual project data and installed-service behavior remain OPEN. The five-second read deadline is checked before and after bounded synchronous filesystem operations; a blocked filesystem syscall itself cannot be interrupted. No real user workspace or database was used in this source qualification.

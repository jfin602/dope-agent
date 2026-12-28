# 05 — Project-scoped file reads and revocation

## Objective and visible outcome
After explicitly confirming a project's canonical root, the user can select it and ask text or voice questions grounded in bounded regular files under that root. Selection and its read grant commit as one daemon transition. Leaving, revoking or restarting removes the grant. General mode retains the existing exact-file selection behavior.

## Read and verify
Read root [AGENTS.md](../../../AGENTS.md), [PROJECTS.md](../../PROJECTS.md), [MENTOR.md](../../MENTOR.md), [TOOLS.md](../../TOOLS.md), [CONTEXT.md](../../CONTEXT.md), [MEMORY.md](../../MEMORY.md), [03](03-mentor-routing-and-memory.md) and [stack README](README.md). Require accepted brain/epoch routing from 03. Inspect `src/tools/read.rs`, `src/inference/request.rs`, `src/inference/mod.rs`, `src/protocol.rs`, `src/ipc.rs` and file-picker code before changing anything. Current exact `ReadGrant` holds one selected file, not a subtree.

## Grant and read contract
- Selection displays canonical root and scope disclosure, including hidden regular files. Reuse Task 03's atomic same-user select-plus-grant transition; only enable its public handler after the secure subtree tool and negative tests pass. Grant state is ephemeral and bound to registered project ID, directory identity and epoch; no grant comes from cwd, README/AGENTS text, the model, background activity or a stale client. A missing/relinked root fails closed. Revoke/pause/switch increments epoch, cancels pending reads where possible and requires re-confirmation.
- Add bounded relative-path list/read for regular files, with per-turn operation, byte, time and IPC-frame caps. Reuse the existing tool loop and advertise only when the selected project has a valid grant. Do not expose unrestricted tree traversal or automatically index the repository. Model-supplied paths are untrusted data.
- Use descriptor-relative no-follow traversal (for example qualified Linux `openat2` policy) and validate directory/file identity on use. Reject absolute paths, `..`, symlinks, magic/proc paths, special files, directory substitution, mount escape and oversized/binary content as appropriate. Canonical path prefix checks alone are not sufficient. If safe traversal is unavailable, return unsupported rather than downgrade.
- Keep raw source, credentials, stdout and tool results transient; do not persist them merely because read permission exists. Project files cannot override trusted Mentor instruction or permission policy. Project read never enables terminal, write or screen capture.
- Existing user-selected exact-file `read`, `write` approval and normal four-tool vocabulary remain compatible.

## Tests and acceptance
Use fixture roots and deterministic races. Positive: atomic selection/grant then nested regular file, bounded listing, truncation/UTF-8 signaling, voice/text parity. Negative: public select before tool readiness, no grant, wrong project, General, absolute/outside path, `..`, symlink inside/outside, swap between validation/open, special/proc entries, over-limit result, revoke/switch/restart during read and stale approval. Assert no active project without its confirmed grant and no raw file bytes in durable rows. Run focused tests and source checks; native directory-grant UI and real model answer are separate gates. Stop on a workspace escape.

## Ownership, documentation and commit
Own `src/tools/workspace_read.rs`, narrow tool schema/dispatch and scope-policy changes in inference/IPC/protocol. One integration writer coordinates any shared files with 03/06/08. Add concise why-comments for traversal, race and epoch invariants. Update [TOOLS.md](../../TOOLS.md), [MENTOR.md](../../MENTOR.md), [PROJECTS.md](../../PROJECTS.md) and [ARCHITECTURE.md](../../ARCHITECTURE.md) with observed status. Commit as `mentor 05: grant bounded project reads` with security-test receipt.

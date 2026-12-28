# Task 04 — Terminal diagnostics confined to selected project

Read docs/PROJECTS.md, docs/MENTOR.md, docs/TOOLS.md and successful task 03 receipts. Inspect existing exact-action approvals in \`src/ipc.rs\` and bounded sequential tool loop in \`src/inference/mod.rs\`.

Add **separate per-project terminal opt-in**, not enabled merely by selection. Propose only typed executable+argv diagnostic commands such as \`cargo check\`, \`cargo test\`, \`cargo clippy\`, \`git status\` and \`git diff\`, validated by Rust with per-command approval as necessary. Do not run model-generated \`sh -c\`/sudo or arbitrary host commands. No terminal tool in general mode or from background observation.

**CWD IS NOT CONFINEMENT.** Use a verified Linux OS sandbox (bubblewrap or demonstrably equivalent), root mounted at /workspace, host home and credentials hidden, network disabled by default, read-only workspace initial profile and isolated writable build/tmp area. No fallback when sandbox prerequisites are missing. Sanitize env; limit runtime, stdout/stderr and process count; terminate children on cancel; include immutable brain ID/root/epoch with proposal and effect. Mutating workspace operations require an explicit separate approved profile. Do not overclaim that cargo test scripts are safe outside sandbox.

Native negative tests must show denial of an outside-root sentinel, home .ssh, host sensitive paths, symlink escape, writable paths, network access, inherited env, orphaned subprocesses, revoked grant, stale project selection and skipped approval. Positive tests run permitted cargo/git diagnostics on isolated fixtures with bounded output and real exit status. Record sandbox/version/config and measured costs.

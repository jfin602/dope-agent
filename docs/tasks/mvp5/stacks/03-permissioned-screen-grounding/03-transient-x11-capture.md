# S3-P3 — transient X11 capture

Status: prepared, not executed. Continue from accepted P2 under the [whole-stack authorization](ORCHESTRATOR.md); commit before P4.

## Prompt

Read the Stack 3 index/orchestrator, P1/P2 receipts, `docs/CONTEXT.md`, `docs/CONFIG.md` and source. Inspect the existing `src/desktop/x11_sticky.rs` (Ctrl+F `x11rb::connect(None)`) for platform conventions and the daemon turn path (`src/inference/mod.rs`, Ctrl+F `fn ask_selected_inner`). Add one narrow X11/Cinnamon capture adapter for an **on-demand interactive request**. Capture only a grant's exact selected window or display when its scope and exclusions can be enforced. Prefer a selected window; reject full-display capture if required exclusions cannot be enforced. Validate current X11 target identity and geometry immediately before capture; missing, changed, hidden, protected or ambiguous target fails closed. Wayland/other desktops report unsupported, not a silent fallback to another target.

Hold at most a small documented number of frames in daemon RAM, with explicit byte, dimension, age and lifetime caps. Use inexpensive duplicate detection only when a capture is requested; no periodic worker, screen polling or model analysis. Keep image bytes out of filesystem, SQLite, IPC, tool messages and logs. Bind each frame to permission epoch, exact scope/target and capture timestamp. Revoke/scope change purges it; a stale frame cannot be relabeled as fresh. Never capture clipboard, keystrokes, raw audio or arbitrary files. Do not claim X11 window metadata reliably detects secrets; if an exclusion cannot be verified, refuse that capture.

## Acceptance and boundary

Fake adapter fixtures must show zero capture calls while off, paused, revoked, private, wrong-scope or excluded; only an explicitly granted request may call capture. Test target replacement/window-ID reuse, changing geometry, unavailable display, exclusions, oversized/damaged image, duplicate, RAM cap, age expiry, revoke during capture and late frame discard. Measure fixture buffer bytes and capture overhead. Compile native X11 code, but do not inspect the owner's live screen for this source gate. Leave provider attachment for P4/P5.

Write `docs/tasks/mvp5/qualification/stack-03-p03.md`. Commit only this boundary as `MVP5 S3 P3: capture bounded scoped X11 frames`. Stop on an unscoped capture or retained revoked frame; otherwise continue to P4.

# Mentor 02 — Projects page source receipt

Date: 2026-12-28. Branch: `codex/mentor-integration`.

## Implemented

- Top-row Projects button opens an exclusive in-window Slint management page. The page shows active and inactive registrations, the canonical source folder, private DB location and invalid-entry status. The header's drag area remains separate from all controls.
- Existing-folder and explicit new-folder flows use the native folder picker or a typed absolute path. The daemon's exact canonical-root/private-brain confirmation is displayed in-window before registration or destructive changes. Cancel denies the daemon's one-use approval.
- Typed create, rename, re-link, unregister, restore and inactive-brain deletion connect to the daemon, refresh the list on success, and show errors on failure. Selection and General Assistant controls are visibly unavailable until the routing/grant tasks qualify them. Terminal Diagnostics is also unavailable.
- Closing the popup cancels an outstanding project confirmation. Settings and Memory cannot replace the Projects page during a pending registry operation.

## Source evidence and limits

`CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify` completed: Slint compilation, all-target check, strict Clippy and tests (327 passed, 8 ignored). Native Mint/Cinnamon/X11 inspection of hit targets, long-name layout, drag, Pin/Sticky, folder picker and repeated show/hide remains OPEN. No real project was registered for this source check; no installed service or actual screen/microphone was used.

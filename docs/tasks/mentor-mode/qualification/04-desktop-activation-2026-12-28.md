# Mentor 04 — desktop activation source receipt

Date: 2026-12-28. Branch: `codex/mentor-integration`.

## Source behavior

The in-window Projects page now offers Select and Return to General Assistant. It waits for the daemon's exact canonical-root confirmation and changes the window title only after a verified `BrainStatus` response. A recurring status read makes a second CLI or desktop client's selection visible, including General on daemon restart and active-project rename. Long names elide in the compact header; the full name and root remain in the Projects page. Settings, Memory, Pin, Sticky and the existing header controls remain in the Slint source layout.

Desktop text and voice Ask now echo the visible brain ID and epoch. The daemon rejects a stale echo before model work. Voice capture keeps its starting scope; transcription checks fresh daemon status before submitting, and a queued transcript becomes a visible unsent preview if the scope changed. Pending UI answer and Memory callbacks are invalidated on a confirmed switch. The selected-brain Memory page uses brain-qualified list/delete and clears rows on a switch. Other project Memory controls remain disabled until Task 09 provides scoped forms. Project selection still gives no terminal, write or screen permission.

## Evidence and open gates

`CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify` completed Slint compilation, formatting, all-target check, strict Clippy and 337 passing tests with 8 ignored. The mock-provider isolation test now sends scoped desktop-style Ask requests and verifies stale text/voice tokens fail before any provider request. Existing source tests cover A/B/General memory IDs, busy transitions and restart to General. The Slint UI was compiled but not exercised in a native Cinnamon window in this receipt. Long-name hit targets, folder confirmation, selected-brain Memory interaction, physical voice, live model and installed-service behavior remain OPEN.

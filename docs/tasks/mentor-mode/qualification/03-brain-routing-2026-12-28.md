# Mentor 03 — internal brain routing source receipt

Date: 2026-12-28. Branch: `codex/mentor-integration`.

## Source result

The daemon owns a General/project brain identity, an unpredictable starting epoch and monotonic per-switch epochs. Each admitted IPC request holds a lease on the selected common-engine instance through provider work, approval and reply delivery. Internal selection validates an active manifest, current schema and pinned canonical root before changing the scope. It rejects a switch while a lease is in flight. The daemon starts in General without restoring a previous project grant.

Project-scoped memory list/delete requests echo brain ID and epoch; stale or unscoped project requests fail before deleting a same-numbered row in another brain. Project Ask uses durable memory even when General is explicitly transient. The background screen and maintenance workers hold the General admission lease for each unit and skip work while a project is active. Legacy screen observation and path-based file requests are rejected in an internally selected project until scoped capabilities are installed. Active re-link/unregister and inactive-brain deletion are fenced.

`CARGO_TARGET_DIR=/dev/shm/dope-agent-mentor-sandbox-target make verify` completed: formatting, all-target check, strict Clippy, 332 tests passed and 8 ignored. Fixtures exercised A→B→General→A engine isolation, separate persisted rows, duplicate memory IDs, stale scope rejection, corrupt DB/moved root rejection, project persistence with General off, exact mock-provider prompt isolation, and a provider-held switch returning busy until the response was delivered. Public `ProjectSelect` and `ProjectGeneral` IPC still reject activation by design. No real user database or source project was opened.

## Open qualification

Secure workspace subtree reads, public selection, selected-brain UI/voice epoch wiring, live model, native desktop, physical speech and installed-service behavior remain OPEN. Task 05 must install descriptor-relative bounded reads before the public selector can be enabled; Task 04 then binds the complete UI and voice flow. This receipt is source evidence for the internal routing boundary, not a shipped Mentor Mode claim.

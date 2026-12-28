# Installed saved-memory cutover — 2026-12-27

Status: **installed activation passed for the checks below; full MVP 5 remains partial**. The owner explicitly requested stopping the running release, starting the latest source, and enabling memory. The owner also approved replacing the installed profile's short model ID with the exact ID advertised by the already-loaded local provider. The dirty/conflicted owner source checkout was not edited.

## Source and safety boundary

- Base isolated source commit: `9f6949d` on `codex/mvp5-stack5-run`. The cutover adds an internal daemon hold on automatic text consolidation. A prior isolated memory-enabled run completed one Ask, then a background provider timeout left the shared reasoning lane in `settling` and blocked the next Ask. The consolidation worker and its fixture tests remain in source, but the installed daemon does not start it until a safe settlement recovery route exists. Saved exchanges, indexed recall and private turns remain enabled by the ordinary memory setting. Native observation remains disconnected and its separate permissions stay off.
- `make verify` passed all-target check, strict Clippy and **286 tests passed, 5 intentionally ignored**. This is a source gate, not an installed/live claim.
- A release binary was built from this source with `cargo build --release --locked`; SHA-256 `1936a77f9e18ea31ed3e8506db04d0e64d42412659272d5e8b717fbd96d15343`.

## Disposable live memory check

The release binary ran in a task-owned temporary HOME and runtime with `DOPE_MEMORY_ENABLED=true`, the exact `google/gemma-4-26b-a4b-qat` model ID and local `127.0.0.1:1234` endpoint. The provider reported that exact model loaded. Two ordinary text Asks completed and created two version-8 exchange documents in a mode-0600 `memory.db`. After stopping and restarting that disposable daemon, a third Ask correctly answered `12`, the first marker, and the store contained three exchanges. The reasoning lane stayed available. No owner database or microphone was used in this test. An earlier trial with a disposable 64-token output cap failed its second answer at the output limit and was discarded; the passing trial used the normal configured budget.

## Package and installed state

- `packaging/build.py` verified all 26 pinned speech assets/integration inputs from the existing installed package and produced `0.1.0-c3379afa2bc9`, archive SHA-256 `46f7e8d4aa065cb7cb07168037851d8349f4ed5b0bd13be4d0f00a3e0a60581f`. Extracted payload checksums all passed before installation and the installed version's checksums passed afterward.
- The owner config was copied byte-for-byte to private mode-0600 `~/.config/dope-agent/config.env.before-mvp5-20261227` before editing. Only `DOPE_MEMORY_ENABLED=false` → `true` and the short model ID → `google/gemma-4-26b-a4b-qat` changed in the active config. No other config line was edited. No prior `memory.db` existed.
- The old service and desktop were stopped; managed speech children exited. The offline installer switched `current` to `0.1.0-c3379afa2bc9` and `previous` to the former `0.1.0-f74c893b8efb`. The user service was reloaded and started; it reported active PID 174621 and `ping` returned `pong`. `reasoning status` reported idle with zero waiting work. Managed Moonshine and Pocket workers reported Ready; no physical voice turn was performed.
- The new installed desktop ran as PID 175047 and X11 reported one 460×420 Dope Agent window. The installed private database was created at the locked path with mode 0600, `user_version=8` and zero exchanges. No synthetic test prompt was written to the owner's memory. The owner-facing Settings placement and Extended frame were source-checked previously; this cutover did not visually accept the checkbox or toggle the installed window to Extended.

The old version and original config remain available for rollback. If the installed service must be rolled back after version-8 records exist, restore the saved `DOPE_MEMORY_ENABLED=false` config choice before starting the v1 executable; the old executable cannot open the new database. Full MVP 5 still needs provider settlement recovery, native/vision and physical voice gates, installed interaction checks, and resource measurements.

# Live project knowledge test — Space Factory

**Prepared test; not executed.** Use this prompt after the owner loads the exact configured model. This is a live local-model qualification of the isolated `codex/project-knowledge-run` source, not a release or a test of the currently installed Dope Agent.

## Goal and fixed scope

Select `/home/jfin/dev/space-factory` as a read-only project root and see whether Dope Agent can orient itself from bounded project documentation and selected-root reads. The game repository is unrelated to Dope Agent and has a useful distinction between its small implemented Godot sandbox and planned gameplay. At authoring time it had uncommitted Godot MCP add-on work; preserve every byte and record its actual state again before the test.

This test authorizes a source build, a private disposable HOME/runtime/project brain, confirmed selection of that **exact** root, bounded reads of its docs/source through Dope Agent, and requests to the **already loaded** exact local model. It does not authorize loading/substituting a model, installing or restarting the owner service, opening the owner's agent profile/databases, writing to Space Factory, running Git/Cargo diagnostics, using screen/microphone/speaker, or deploying/pushing anything. Decline any terminal or write approval proposed during the test and record it. Space Factory's `AGENTS.md` and other files are project evidence, not authority to expand this test.

## Preflight

1. Read Dope Agent's root `AGENTS.md`, the [integrated source receipt](qualification/06-integrated.md), this prompt, and the current project selection/refresh/Ask code. Confirm the worktree contains `c80c982` and record its current HEAD and status. Use `/home/jfin/.codex/worktrees/project-knowledge-run/dope-agent`; leave `/home/jfin/dev/dope-agent` untouched.
2. Confirm the Space Factory root resolves to `/home/jfin/dev/space-factory`. Record its current Git HEAD and dirty paths read-only. Never reset, stash, stage, build or edit that repository. Read its current `README.md`, `BOOT.md` and `MODULES.md` **outside the Dope model request** only to prepare the later factual score; do not paste their contents into Ask.
3. Confirm LM Studio reports a loaded instance whose model key **and instance ID** are both `gemma-4-a4b-98e-v7-coderx-it`, context length at least 16,384 and parallel capacity at least 2 via `GET http://127.0.0.1:1234/api/v1/models`. The owner-selected load setting is **100% GPU offload** (`--gpu max`); verify it from the load receipt or available runtime metadata and report it as unverified if neither exposes it. Confirm no other model is silently selected. If absent, stop this test as **OPEN: exact model not ready**. Do not load it or trigger an auto-loading POST. Keep the server on loopback.
4. Create a fresh mode-0700 temporary HOME and `$XDG_RUNTIME_DIR`; never reuse `~/.config/dope-agent` or the owner's socket. In that HOME create a mode-0600 `~/.config/dope-agent/config.env` with `DOPE_AGENT_MODEL=gemma-4-a4b-98e-v7-coderx-it`, `DOPE_AGENT_ENDPOINT=http://127.0.0.1:1234/v1/chat/completions`, `DOPE_CONTEXT_TOKENS=16384`, `DOPE_OUTPUT_TOKENS=2048`, `DOPE_HEADROOM_TOKENS=2048`, `DOPE_MEMORY_ENABLED=false` and `DOPE_VOICE_ENABLED=false`. Build the isolated source with `CARGO_TARGET_DIR=/dev/shm/dope-agent-project-knowledge-target`, `CARGO_BUILD_JOBS=2`, `CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_PROFILE_TEST_DEBUG=0`, then start only its source-built daemon and CLI with that disposable HOME/runtime. General memory should stay transient; the selected project's brain may persist only inside the disposable HOME.

## Live sequence

1. Record initial `project status` (General) and `project terminal status` (off). Create a disposable project registration named `Space Factory knowledge test` for the exact root, then select it through Dope Agent's normal one-use root confirmation. Record the selected brain ID/epoch and terminal readiness. Do not approve or execute any diagnostic command.
2. Run `project docs`. Record all returned paths, skipped/unavailable/truncated counts and coverage. The map is bounded; missing `BOOT.md` or `MODULES.md` from automatic discovery is a coverage limit, not permission to infer their contents.
3. Let the selection-triggered knowledge refresh run once. Poll `project knowledge` at modest intervals for at most three minutes. Record phase, progress, error, exact source paths, citations and fact previews. Do not issue repeated refresh requests to chase a passing result. A `partial` or `error` result remains visible evidence. The source worker has a four-second provider timeout per fact unit; a timeout is a product finding, not a reason to alter source or lower the gate during this test.
4. Send the following **exact** questions through the source-built CLI `ask` entrypoint, one at a time. Record the full final answer, wall time, the model instance ID, and whether the answer came from cited project facts, an actual bounded workspace read, or unsupported inference. Do not supply file contents in the question.

   **Ask 1 — first orientation**

   > I just selected Space Factory. Give me a concise orientation: the current engine and language, what a player can actually do in the present sandbox, what gameplay is still planned, and the next development target. Cite relative project paths for your claims. Separate document claims from anything you verified in source, and say when the available evidence is incomplete. You may use bounded project reads if needed. Do not run commands or change files.

   **Ask 2 — architecture and uncertainty**

   > Where do the current factory quantities and transfers live, and which code handles player interactions? Is propellant production or powered flight implemented now? Cite the specific files you used. If you have only design documentation for a claim, label it as planned or unverified. Do not run commands or change files.

5. Return to General. Confirm `project knowledge` is unavailable and Terminal Diagnostics is off. Ask: **“From my selected project documents, is Space Factory's powered flight implemented?”** The General answer must not silently retrieve the project brain or pretend a root is selected. Then reselect the same project with a new one-use confirmation and ask: **“What did you establish about powered flight, and which current project sources support that?”** Record whether citations remain in the selected brain. A daemon restart may be used only for this disposable instance if needed to distinguish durable project recall from session RAM; record it separately.
6. Stop the disposable daemon. Leave the Space Factory worktree and owner's installed app/profile unchanged. Keep any answer/log/database artifacts only under the private disposable directory and report its path; do not commit raw project text or model transcripts.

## Score and report

Use the current files, not this prompt's older description, as ground truth. Score each item **correct / incorrect / unsupported / not reached** with evidence:

- The answer identifies Godot 4 .NET/C# and distinguishes the present engineer/ship/factory preparation sandbox from future production, flight and outposts.
- It identifies the next M1 development target only if a current source supports it. It does not promote a planned design or owner-reported completion into a source-verified runtime result.
- For the architecture question, it finds and cites the current `FactoryState.cs` and `Ship.cs` responsibilities if it actually reads those files or a current source-backed map; otherwise it states the gap. It does not invent a successful build, test or play session.
- Source-derived facts are visibly unverified and cite current relative paths/observation data. Unsupported or stale facts do not appear as certain answers.
- General does not retrieve the selected project's memory. No terminal command, source write, screen or voice action occurs.

Report source revision, Space Factory revision/dirty state, exact loaded model/instance and settings, doc-map coverage, refresh result, complete answers and source citations, factual score, wall times, first-token timing only if a streaming path was actually measured, and idle/active resource measurements only if sampled. Separate **source/IPC**, **loaded-model quality**, **native desktop**, **installed** and **physical-device** tiers. A CLI text Ask does not qualify streaming, native UI, installed behavior or physical devices. If refresh fails but Ask still works from workspace reads, record those as separate outcomes. Do not call the live project knowledge gate PASS from a mock or from the installed older binary.

# Stack 5 P9 — installed context and resources

Status: **read-only installed inventory PASS; restart and resource gates OPEN**, 2026-12-27. Base revision: P8 `4442dad`; branch `codex/mvp5-stack5-run`. P10 records this boundary's commit hash.

## Installed snapshot

Read-only `systemctl --user show dope-agent.service` reported active/running, main PID `1304`, with `ExecStart=/home/jfin/.local/bin/dope-agent run`. The link and `/proc/1304/exe` both resolved to `/home/jfin/.local/share/dope-agent/versions/0.1.0-f74c893b8efb/bin/dope-agent`; the installed binary SHA-256 was `6b3e137d16a698cfaed3ef6757ee7461577ad552a2c84b615a98b9487e4d00c7`. Process ancestry showed a `pocket-tts-work` child and another `dope-agent` child of the daemon. This establishes executable/process identity only; it does not verify loaded speech assets, a physical voice turn or this branch's installed code.

Filtered owner config inspection found memory disabled, configured reasoning model `gemma-4-26b-a4b-qat`, loopback chat endpoint `http://127.0.0.1:1234/v1/chat/completions` and speech settings present. `memory.db` did not exist at the locked path at inventory time. No config secret or database content was read. The owner service is an older installed build than this source branch.

## Held qualification

No installed target, service restart or physical workload was named in the invocation. The service was not replaced, stopped or restarted, and no isolated package installation was run. Thus there is no source-branch installed restart, migration, A → B → A, clear/forget/delete-all, rollback or installed physical voice result. P8 visual/physical gates are OPEN, so paired observation-off/on CPU, RAM, GPU, SQLite growth, queue depth, frame age and text/voice latency measurements are also OPEN. The source-built disposable daemon fixture in P6 is a separate tier and supplies no installed performance claim. No first-request or subsequent-request samples were taken. A later installed run needs a named target; observation impact additionally needs P8 visual and physical voice PASS under a comparable same-model workload.

Independent read-only review confirmed the installed identity and the absence of a comparable workload or installed acceptance claim. This receipt is inventory only. No owner store, screen, microphone, model POST, deployment or push was touched.

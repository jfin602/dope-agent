# Stack 5 P7 — exact local image provider

Status: **OPEN; exact configured ID absent from the running endpoint**, 2026-12-27. Base revision: P6 `a41fd19`; branch `codex/mvp5-stack5-run`. P8 records this boundary's commit hash.

## Read-only identity check

The owner config still names `DOPE_AGENT_MODEL=gemma-4-26b-a4b-qat` and loopback `http://127.0.0.1:1234/v1/chat/completions`. A read-only GET of `http://127.0.0.1:1234/v1/models` with `curl --fail --max-time 3 --max-filesize 32768` succeeded and advertised `google/gemma-4-26b-a4b-qat`, but did **not** advertise the exact configured string. The prefix difference is material to the source's exact-ID capability check. Other advertised models do not stand in for the configured one. Independent read-only review found no identity or evidence-interpretation overclaim.

## Result and dependency

No image POST, model load, model substitution, proof-cache admission, synthetic coarse request or real screen capture occurred. Image format, image comprehension, token/context behavior, timeout and unsupported-response behavior are therefore **unproved on the configured provider**. The source has fake-provider checks for those paths, including cache invalidation on endpoint/model change and interactive admission between probes; those are not live capability evidence. The text-only source path remains available. P8's visual grounding test is held until the exact configured ID is advertised and P7's synthetic proof passes under a separately named live scope.

This is an OPEN external evidence boundary, not a failed source test or a provider PASS. No owner database/service, microphone, deployment or push was touched.

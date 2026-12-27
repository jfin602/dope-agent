# Stack 3 P4 — bounded local image request

Status: **source/fixture PASS; real-provider OPEN**, 2026-12-26. Base revision: `d88505d` (P3). Branch: `codex/mvp5-stack3-run`.

## Visible result and authority

A typed image encoder converts only canonical X11 depth-24, 32-bit little-endian TrueColor BGR pixels to bounded RGB PNG. It reduces each side to at most 512 pixels and rejects damaged, alpha-bearing or oversized input. The local chat body places one `data:image/png;base64` part alongside text in the latest user message. System content and paired tool messages remain text, in order. The image is a transient request value, not a saved exchange or tool argument.

A provider capability token is issued only after `/v1/models` reports the exact configured model and the same local endpoint answers two distinct synthetic color PNG probes through the image body. The token is bound to that endpoint/model; the completion path rechecks one bounded user image and rejects a mismatch. HTTP redirects are disabled for model-list, text, streamed and image requests so an image-bearing POST cannot follow a redirect to another host. Both completion modes retain existing response/stream limits and an eight-second image request timeout.

The body fit check counts serialized text, trusted instructions, enabled tool schemas, paired tool results and output/headroom reserve, plus a conservative pixel/compressed-byte image charge and envelope margin. PNG is capped at 1 MiB; image count is one. This is a local estimate, not a provider tokenizer or a proof of model vision. P5 must handle an unsupported/unverified provider as an explicit text-only outcome. No live screen is attached in P4.

## Checks and evidence level

With RAM-backed Cargo output (`CARGO_TARGET_DIR=/dev/shm/dope-agent-stack2-target`, `TMPDIR=/dev/shm/dope-agent-stack3-tmp`, two jobs, incremental off, debug info off):

- `cargo test inference::image:: --quiet` — five focused fixtures passed.
- `make verify` — format, all-target compile, strict Clippy and tests PASS; 195 passed, 0 failed, 5 intentionally ignored device/asset tests.
- `git diff --check` — PASS.

Fake HTTP fixtures inspect exact model ID, JSON role/content parts, streaming flag, one image, tool-call/result pairing, PNG pixel bytes, color-probe order, mismatch refusal, body budget refusal, malformed response, cancellation before request and redirect refusal. The read-only P4 review found redirect exfiltration and depth-32 transparency risks; both were repaired and fixture-checked. It also noted that in-flight cancellation and post-send epoch checks belong to P5; source proof does not imply native/model acceptance.

The owner config names model `gemma-4-26b-a4b-qat` at `http://127.0.0.1:1234/v1/chat/completions`. A read-only bounded GET of `/v1/models` returned HTTP 200 and 1,291 bytes but did **not** report that exact model ID. No model load, service change, synthetic image POST or live screen access followed. Real-provider capability is **OPEN**. The fake server establishes only the request contract.

## Gate and next dependency

P4 source/fixture gate: **PASS**. P5 must wire an explicit foreground screen-intent turn to this path, perform pre-send/post-response epoch checks, keep screen-intent text and answer transient even with persistence enabled, and report text-only honestly when the exact provider capability remains unverified. Native screen, physical voice and installed-service checks remain OPEN.

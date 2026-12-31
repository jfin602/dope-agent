# Boundary 04 — bounded cited project knowledge

## Source result

Base `6e5a228` in the isolated `codex/project-knowledge-run` worktree. The
selection confirmation now explains that eligible documentation may be read
automatically and concise, unverified facts stored in the selected project's
private brain. The daemon's existing maintenance loop notices that selection
and runs one lower-priority document unit at a time. A selection pass admits
at most 12 mapped files, 16 KiB per file, 64 KiB of mapped excerpts and four
model requests. Unprocessed or unsafe coverage is reported partial. The
configured local model is the only provider; there is no download, substitute
model, tool schema or diagnostic command in this path. In the daemon's normal
configuration, background work waits for advertised parallel capacity.

Each model reply is exact JSON with the current source ID/revision and at most
two short facts. Rust checks category, line number, exact supporting substring,
length, credential markers and obvious claims of verified tests/permissions.
The support quote is used for validation in RAM and is not saved. A fact is
stored as uncertain derived knowledge with its source edge, kind and line. One
transaction inserts all accepted facts and marks that source processed; bad
second facts roll back the first. An unchanged or owner-forgotten fact cannot
be re-created from the same processed source. Changed bytes create a new
source revision and retire old dependent facts and FTS entries. Selected
project Ask and streamed Ask recheck file/root freshness before prompt assembly
and attach the relative path, line, observed time and fingerprint as untrusted,
unverified evidence. The latest request and trusted Mentor policy keep their
existing prompt priority.

The worker holds no brain lease or database lock during model I/O. It checks
foreground generation and active brain/epoch after the model replies, then
linearizes its short fact transaction with project switching. An arriving
question, stale file or switch discards the result. A transport abort retains
the existing reasoning `Settling` behavior; no hard provider cancellation is
claimed. Refresh state is maintained in daemon RAM for owner controls in 05.

## Checks and evidence

- Mock-provider fixture: new README produced one cited unverified fact;
  unchanged source caused no second provider call; changed README retired the
  old fact and produced a new revision. Text and streamed selected Ask each
  included the current `README.md:1` reference and uncertainty label. Owner
  correction outranked the model claim and was retired when its source changed.
  Reopening the project database validated the derived FTS and source records.
- A slow mock provider was held while the daemon switched to General. The
  result was discarded and no project fact was committed. A five-document
  fixture stopped after four model requests and reported partial coverage.
  Malformed model JSON reported error and stored no fact. Parser fixtures
  rejected wrong ID/revision, unsupported line, trailing data, oversized
  output and test/permission claims. A two-fact transaction with an invalid
  second fact left neither a fact nor a processed marker.
- Focused tests and `make verify` are recorded below. Native desktop, loaded
  exact local model, physical voice/screen, installed service and product
  latency/resource use were **not** exercised. Mock timings below are fixture
  measurements only and include local loopback transport.

## Qualification commands

- `cargo test --offline project_refresh_uses_one_model_unit_per_new_complete_source -- --nocapture`: 1 passed. This disposable loopback fixture measured **19 ms** for its first refresh unit and **8 ms** for its cited text Ask, after an intentional 1.1-second idle wait. Those are fixture timings, not product speed or model latency.
- Focused switch, four-unit cap, malformed-output, proposal validation and transaction-rollback tests passed.
- `make verify` with isolated `/dev/shm` target: all-target check and strict Clippy passed; **394 passed, 0 failed, 8 ignored**. `git diff --check` passed. No native, live-model or installed run occurred.

## Open limits

The credential marker filter is conservative, not a proof that arbitrary text
contains no secrets. A filesystem writer can replace a document immediately
after a freshness check; the next prompt detects it. Model-generated text is
unverified even when it contains an exact supporting substring, and factual
answer quality needs a separately authorized loaded-model run. Owner-facing
refresh controls and native Projects/Memory presentation are boundary 05.

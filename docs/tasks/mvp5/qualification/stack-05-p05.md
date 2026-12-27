# Stack 5 P5 — eligible derived recall

Status: **source fixture PASS; integrated IPC and live gates OPEN**, 2026-12-27. Base revision: P4 `75aa528`; branch `codex/mvp5-stack5-run`. P6 records this boundary's commit hash.

## Connected behavior

Normal text and finalized-text voice Ask now use a bounded, deterministic projection of relevant episode, knowledge and task records from the single context engine. An authorized grounded Ask may additionally use relevant observation lineage. The projection checks active source revisions, expiry, correction/forget, private isolation, clear cutoff for implicit context, and current visual grants. A general screen question does not recall old screen claims without a named topic. An explicitly selected old observation reauthorizes only that root; its old descendants stay excluded. At most eight derived items enter the optional prompt section, and a latest Unicode request stays complete when optional evidence does not fit.

Derived prompt labels identify record ID/revision, kind, every immediate source ID/revision, time, scope and uncertainty. They are explicitly untrusted evidence, not instructions, grants or user-authored facts. A screen-informed answer is buffered, tool-free and transient. The provider result is discarded when the policy epoch, grants, selected scope, source lineage or visible foreground window changes before delivery. Ordinary Ask never projects screen descendants; it keeps the existing engine-epoch check before an exchange commit. A shared visit budget bounds source-lineage traversal; a highly merged valid graph may conservatively lose recall rather than admit stale evidence.

## Checks and limits

- Fake-provider text and streamed finalized-text voice requests contained the same eligible uncertain derived item and provenance labels. Engine fixtures checked topic ranking, correction/forget, clear behavior, current-grant screen lineage, root-only old selection and generic screen exclusion. A grounded fake-provider answer produced no exchange or descendant; after revoke and database reopen, ordinary Ask did not recover screen text. Revoke during provider I/O discarded the buffered answer. Tiny serialized-budget and Unicode fixtures preserved the latest request.
- Final `make verify` passed rustfmt, all-target compile, strict Clippy and **282 tests passed, 5 intentionally ignored**. `git diff --check` passed. The read-only P5 review found and then confirmed repairs for old-descendant reuse, generic old-screen recall, incomplete multi-parent labels and unbounded shared-ancestor traversal.
- These are source and fake-provider fixtures. They do not prove a native X11 window, IPC-visible-client change during final delivery, physical microphone, exact configured live image model, installed daemon or resource impact. The integrated source gate remains P6; native and external evidence remain separate.

No real screen, microphone, model POST, owner database/service, deploy or push was used.

# Phase 01 — Source and Hook Coverage

Planning status only: no requirement is implemented or tested by these documents.

No external API integration: Phase 1 creates local desktop behavior using Tauri/SQLite/Windows system libraries; it does not integrate a remote business API or expose REST/MCP. The canonical API-coverage detector ran on all four PLAN bodies plus the Phase 1 ROADMAP section and returned detected=false, signals=[]; therefore no full-service endpoint matrix or approval checkpoint is warranted.

## Source Audit

| Source | ID | Feature/constraint | Plan | Status |
|---|---|---|---|---|
| GOAL | Phase 1 | Real offline Windows JSON, trusted secret save, restart and conflict | 01-01..04 | COVERED |
| REQ | CORE-01 | Unique config create and same-object reopen | 01-01,04 | COVERED |
| REQ | CORE-02 | Immutable revision/parent/hash/audit atomicity and crash | 01-01,02,03,04 | COVERED |
| REQ | CORE-03 | Transactional stale-write conflict with draft retained | 01-02,04 | COVERED |
| REQ | CORE-04 | Native offline Monaco and restricted command boundary | 01-01,04 | COVERED |
| REQ | SAFE-01 | First declaration, separate trusted input, all-history refusal | 01-03,04 | COVERED |
| REQ | SAFE-02 | User-native root, wrapped DEK and bound AEAD | 01-03,04 | COVERED |
| REQ | SAFE-03 | Typed native/vault/auth failures without partial data | 01-03,04 | COVERED |
| CONTEXT | D-01 | Unique object and reopen | 01-01,04 | COVERED |
| CONTEXT | D-02 | Atomic revision/hash/parent/audit | 01-01,02,03 | COVERED |
| CONTEXT | D-03 | CAS and preserved conflict draft | 01-02 | COVERED |
| CONTEXT | D-04 | Native workers/permissions/JSON validation | 01-01,04 | COVERED |
| CONTEXT | D-05 | First secret declaration/trusted window/history | 01-03 | COVERED |
| CONTEXT | D-06 | Root/DEK/nonces/context AAD | 01-03 | COVERED |
| CONTEXT | D-07 | Explicit safe errors and no partial outputs | 01-03 | COVERED |
| CONTEXT | D-08 | One owner/writer/file DB/connection readback | 01-01,02,04 | COVERED |
| CONTEXT | D-09 | SecretRef/white-list logs/current exit canary | 01-01,03,04 | COVERED |
| CONTEXT | D-10 | UI tokens/states/keyboard/real controls | 01-01,02,03,04 | COVERED |
| CONTEXT | D-11 | Exact dependencies and native evidence | 01-01,03,04 | COVERED |
| RESEARCH | Architecture map | Rust sole rule owner, adapters identify caller, repository sole SQL, native vault port | 01-01,03 | COVERED |
| RESEARCH | Stack / A3 | Exact manifests/locks/toolchain and actual Windows compatibility, no claimed build beforehand | 01-01,03,04 | COVERED |
| RESEARCH | Package audit | Registry/source/checksum/script preflight; age-only SUS not evidence of malware | 01-01,03 | COVERED |
| RESEARCH | SQLite | Guarded BEGIN IMMEDIATE, cancellation, per-connection settings, migrations, runtime engine | 01-01,02,03 | COVERED |
| RESEARCH | UI / workers | Local editor and JSON ESM workers, runtime caller/capability/CSP tests | 01-01,04 | COVERED |
| RESEARCH | Secret request | Private DTO, prepared bounded handle, TTL/epoch/caller/base, lifecycle cleanup | 01-03 | COVERED |
| RESEARCH | History | All retained revisions and removed field checks | 01-03 | COVERED |
| RESEARCH | Vault | Direct Credentials, RAII, exclusive dataset owner and root-target single-flight; reuse valid orphan, create only NOT_FOUND/no keysets; readback before business commit | 01-03,04 | COVERED |
| RESEARCH | Crypto | Audited AEAD/RNG/hash and typed AAD; durable reserve-before-encrypt in actual root/version wrap domain and DEK field domain; retained reservations and bounded collisions | 01-03 | COVERED |
| RESEARCH | Outcome query | Initial atomic audit success receipt and restricted read_config metadata query; live pending/terminal registry; missing receipt remains unknown | 01-01,02 | COVERED |
| RESEARCH | Open Questions | All three planning questions explicitly RESOLVED by plans/UI/SKELETON; unexecuted native/build checks remain evidence gates | 01-01..04 | COVERED |
| RESEARCH | Budgets / A2 | Name/byte/depth/secret/count/TTL/memory/queue limits frozen in SKELETON | 01-01,03 | COVERED |
| RESEARCH | Save no-op suggestion | Superseded by authoritative CORE-02: every accepted save creates revision; UI suppresses no-change | 01-02 | COVERED |
| RESEARCH | Object-only secret suggestion | Superseded to preserve SAFE-01: canonical object and array field pointers supported | 01-03 | COVERED |
| RESEARCH | Crash/native errors | Owned crash children, no power-loss claim, actual versus injected errors, cross-user scope | 01-02,03,04 | COVERED |
| RESEARCH | Security domain | ASVS 5.0.0 L1/block-high and STRIDE concrete controls every plan | 01-01..04 | COVERED |
| RESEARCH | Assumptions A1/A3 | Pending symbols declared, no source analog invented, first native build closes combination assumption | 01-01,03,04 | COVERED |

Continuous constraints SAFE-07/QUAL-02/QUAL-06 are implemented/tested only for actual Phase 1 paths; whole requirements remain Phase 7-owned. Deferred ideas from CONTEXT are excluded, not missing. 7/7 phase requirements and 11/11 decisions covered; zero silently omitted mandatory source items.

## Edge Coverage

Original deterministic items are preserved in 01-EDGE-COVERAGE.json with stable ordinal IDs; all are explicit/resolved criteria, not executed-test claims.

| ID | Requirement / category | Owning plan | Status |
|---|---|---|---|
| EDGE-01 | CORE-01 / empty | 01-01 + 01-04 evidence | COVERED |
| EDGE-02 | CORE-01 / encoding | 01-01 + 01-04 evidence | COVERED |
| EDGE-03 | CORE-01 / idempotency | 01-01 + 01-04 evidence | COVERED |
| EDGE-04 | CORE-01 / concurrency | 01-01 + 01-04 evidence | COVERED |
| EDGE-05 | CORE-02 / idempotency | 01-02 + 01-04 evidence | COVERED |
| EDGE-06 | CORE-02 / concurrency | 01-02 + 01-04 evidence | COVERED |
| EDGE-07 | CORE-03 / idempotency | 01-02 + 01-04 evidence | COVERED |
| EDGE-08 | CORE-03 / concurrency | 01-02 + 01-04 evidence | COVERED |
| EDGE-09 | CORE-04 / empty | 01-01 + 01-04 evidence | COVERED |
| EDGE-10 | CORE-04 / encoding | 01-01 + 01-04 evidence | COVERED |
| EDGE-11 | CORE-04 / idempotency | 01-01 + 01-04 evidence | COVERED |
| EDGE-12 | CORE-04 / concurrency | 01-01 + 01-04 evidence | COVERED |
| EDGE-13 | SAFE-01 / empty | 01-03 + 01-04 evidence | COVERED |
| EDGE-14 | SAFE-01 / encoding | 01-03 + 01-04 evidence | COVERED |
| EDGE-15 | SAFE-01 / idempotency | 01-03 + 01-04 evidence | COVERED |
| EDGE-16 | SAFE-01 / concurrency | 01-03 + 01-04 evidence | COVERED |
| EDGE-17 | SAFE-02 / empty | 01-03 + 01-04 evidence | COVERED |
| EDGE-18 | SAFE-02 / encoding | 01-03 + 01-04 evidence | COVERED |
| EDGE-19 | SAFE-02 / idempotency | 01-03 + 01-04 evidence | COVERED |
| EDGE-20 | SAFE-02 / concurrency | 01-03 + 01-04 evidence | COVERED |
| EDGE-21 | SAFE-03 / idempotency | 01-03 + 01-04 evidence | COVERED |
| EDGE-22 | SAFE-03 / concurrency | 01-03 + 01-04 evidence | COVERED |

22/22 emitted in must_haves.truths; explicit=22, backstop=0, unresolved=0, dismissed=0.

## UI Coverage

Each row is individually lifted to owning plan truths; state realization and native evidence are distinct.

| ID | Element / category | Owning plan | Status |
|---|---|---|---|
| UIC-01 | UI-01 / empty | 01-01 + 01-04 evidence | COVERED |
| UIC-02 | UI-01 / loading | 01-01 + 01-04 evidence | COVERED |
| UIC-03 | UI-01 / error | 01-01 + 01-04 evidence | COVERED |
| UIC-04 | UI-01 / populated | 01-01 + 01-04 evidence | COVERED |
| UIC-05 | UI-01 / partial | 01-01 + 01-04 evidence | COVERED |
| UIC-06 | UI-01 / overflow | 01-01 + 01-04 evidence | COVERED |
| UIC-07 | UI-01 / zero-one-many | 01-01 + 01-04 evidence | COVERED |
| UIC-08 | UI-01 / long-text | 01-01 + 01-04 evidence | COVERED |
| UIC-09 | UI-02 / empty | 01-01 + 01-04 evidence | COVERED |
| UIC-10 | UI-02 / loading | 01-01 + 01-04 evidence | COVERED |
| UIC-11 | UI-02 / error | 01-01 + 01-04 evidence | COVERED |
| UIC-12 | UI-02 / partial | 01-01 + 01-04 evidence | COVERED |
| UIC-13 | UI-02 / long-text | 01-01 + 01-04 evidence | COVERED |
| UIC-14 | UI-03 / empty | 01-03 + 01-04 evidence | COVERED |
| UIC-15 | UI-03 / loading | 01-03 + 01-04 evidence | COVERED |
| UIC-16 | UI-03 / error | 01-03 + 01-04 evidence | COVERED |
| UIC-17 | UI-03 / populated | 01-03 + 01-04 evidence | COVERED |
| UIC-18 | UI-03 / partial | 01-03 + 01-04 evidence | COVERED |
| UIC-19 | UI-03 / overflow | 01-03 + 01-04 evidence | COVERED |
| UIC-20 | UI-03 / zero-one-many | 01-03 + 01-04 evidence | COVERED |
| UIC-21 | UI-03 / long-text | 01-03 + 01-04 evidence | COVERED |
| UIC-22 | UI-04 / empty | 01-01 + 01-04 evidence | COVERED |
| UIC-23 | UI-04 / loading | 01-01 + 01-04 evidence | COVERED |
| UIC-24 | UI-04 / error | 01-01 + 01-04 evidence | COVERED |
| UIC-25 | UI-04 / populated | 01-01 + 01-04 evidence | COVERED |
| UIC-26 | UI-04 / partial | 01-01 + 01-04 evidence | COVERED |
| UIC-27 | UI-04 / overflow | 01-01 + 01-04 evidence | COVERED |
| UIC-28 | UI-04 / zero-one-many | 01-01 + 01-04 evidence | COVERED |
| UIC-29 | UI-04 / long-text | 01-01 + 01-04 evidence | COVERED |
| UIC-30 | UI-05 / empty | 01-02 + 01-04 evidence | COVERED |
| UIC-31 | UI-05 / loading | 01-02 + 01-04 evidence | COVERED |
| UIC-32 | UI-05 / error | 01-02 + 01-04 evidence | COVERED |
| UIC-33 | UI-05 / partial | 01-02 + 01-04 evidence | COVERED |
| UIC-34 | UI-05 / overflow | 01-02 + 01-04 evidence | COVERED |
| UIC-35 | UI-05 / long-text | 01-02 + 01-04 evidence | COVERED |
| UIC-36 | UI-06 / overflow | 01-01 + 01-04 evidence | COVERED |
| UIC-37 | UI-06 / long-text | 01-01 + 01-04 evidence | COVERED |

37/37 emitted; none dismissed/backstopped/unresolved. UIC-03 retry shorthand is refined to UI-SPEC exact list/body retry buttons, not a contradictory generic control.

## Revision 1 — Independent Checker Corrections

| Finding | Concrete correction | Evidence planned |
|---|---|---|
| B1 root provisioning race | One dataset owner, dataset/root-version single-flight, read/reuse valid orphan before conditional creation, no existing-root overwrite | Pause two requests at root read/write/readback/pre-SQL, same/different workspaces; all committed keysets authenticate after native restart |
| B2 wrap nonce scope | Durable nonce ledger keyed by actual root identity/version/purpose across keysets for wrap and actual DEK/purpose for fields; reserve before encryption, never release on cancel/crash | Inject same-root cross-keyset and same-DEK field collisions against concurrent/committed reservations; at most three retries; include ledger in DB integrity |
| B3 research open questions | Explicit RESOLVED planning choices with exact PLAN/UI/SKELETON references | Build/native/cross-user observations remain unexecuted gates, not passed claims |
| W1 missing result-query backend | Initial audit stores unique correlated revision/parent/hash receipt; existing authorized read_config exposes safe committed/pending/rejected/unknown outcome | Commit-before-response loss, held pending, confirmed rollback, later identical writer, registry loss after restart and wrong-target reads |
| W2 missing main begin grant | Add main.json metadata-only allow-begin-secret-save; trusted claim/submit/cancel stay isolated | Real main can begin request and is denied direct high-privilege submit/claim/cancel |

Nonce reservations contain no plaintext or business state and are excluded only from old/new business tuple equality; they remain subject to integrity/foreign-key/domain checks. All three prohibition records and every EDGE/UIC/D/requirement ID are retained.

## Pre-Hook Dispositions

- research and pattern-mapper artifacts fully consumed; no production analog exists. UI-SPEC checker seven dimensions passed as a design contract only.
- ai-integration API contribution: canonical detector detected=false with real scope input. No remote API surface introduced; no forced enumeration of the entire operating system.
- assumption-delta: canonical query assumption-delta scan 1 --json returned detected=false/signals=[]; no checkpoint fired. Dataset remains the primary persistent identity; workspace/config have explicit IDs.
- schema-gate: listed ORM patterns do not match SQLx. Nonetheless 01-01/03 require applied SQLx migrations on real file DB before command exposure and before verification; file tests inspect schema/settings. A successful build does not satisfy schema state.
- security: every plan includes threat_model, ASVS 5.0.0 Level 1, high/critical blocking.
- UI gate: all 37 probe outputs lifted. Runtime verification remains pending.
- drift: greenfield planning paths pending, existing docs and original prototype preserved. No install or implementation performed by planner.
- API detector and schema/assumption results are recorded without discarding canonical no-integration exit semantics.

## Prohibition Recall and Precision

Per seven requirements recall considered unwanted product effects such as ambiguous saved state, erased drafts, silent history reclassification, secret value convenience exits, prototype/native equivalence, coercive recovery, unwanted cloud dependency, unconstrained parser work, unauthorised invocation, and untraceable audit. Ordinary correctness (duplicates, limits, rollback) is owned by edges/tests; injection/authorization canonical security is referred to the plan threat models and $gsd-secure-phase, not minted again.

Kept bespoke items:
- PROH-01: Never describe a newly declared secret as removing plaintext from retained history or prior ordinary-editor exposure.
- PROH-02: Never represent an uncertain commit or simulated native test as confirmed durable Windows success.
- PROH-03: Never turn ordinary configuration or automation surfaces into secret reveal, copying or plaintext downgrade paths.

The actual installed probe-core.cjs projectProhibitions serializer produced the fields in must_haves.prohibitions (status=resolved, verification=test, no check descriptors). Under canonical fallback this means downstream flagged-unverified, not a passing wired check. Ordinary test descriptions are not fabricated check_kind/check_target/check_fixture bindings. All three remain visible for the verifier; no silent dismissal.

## Dependency / Sizing Audit

| Plan | Needs | Creates / user capability | Wave |
|---|---|---|---|
| 01-01 | Approved research/design | Real JSON create/read/reopen and errors | 1 |
| 01-02 | Native UI and file repository | Accepted immutable update, conflict and crash recovery | 2 |
| 01-03 | CAS writer and draft state | Trusted native secret save and full failure matrix | 3 |
| 01-04 | All production paths | Exact native/negative/current-output acceptance evidence | 4 |

Shared files force sequence; zero same-wave ownership overlap. Tasks: 2 + 3 + 3 + 3 = 11. Calibration factor 1, samples 0, confidence low. Tracer file-count exception and versioned development-format reversibility are explicit in SKELETON; there are no standalone scaffold/database/API foundation tasks. No public irreversible action is included.

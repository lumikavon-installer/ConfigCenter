---
phase: 01-secure-save-reopen
verified: 2026-09-10T02:08:03Z
status: passed
score: 8/8 must-haves verified
behavior_unverified: 0
overrides_applied: 0
human_verification_count: 0
human_verification: []
---

# Phase 1: 安全保存与重启读取 Verification Report

**Phase Goal:** 用户可在真实 Windows 桌面离线编辑 JSON，安全保存含秘密引用的配置，退出重启后可靠读取且不会覆盖并发更新。
**Verified:** 2026-09-10T02:08:03Z
**Status:** passed
**Re-verification:** Yes — after persisted manual evidence was completed

## User Flow Coverage

| Step | Expected | Codebase/evidence | Status |
| --- | --- | --- | --- |
| Open the default Windows desktop offline and edit JSON | Bundled Monaco and JSON worker load locally; invalid JSON can be located and corrected | `src/editor/main.tsx:3-15,58-115`; MANUAL-OFFLINE passed against the default release with Windows `Microsoft Windows NT 10.0.26200.0` and WebView2 `152.0.4191.66` | ✓ VERIFIED |
| Create and save a uniquely named JSON config | UI invokes restricted create/update IPC; Rust validates and commits through the single writer to file SQLite | `src/editor/main.tsx:50-55,185-199`; `src-tauri/src/lib.rs:131-170`; `src-tauri/src/application.rs:21-52`; `src-tauri/src/sqlite.rs:140-200`; EDGE-01..06 automated mappings pass | ✓ VERIFIED |
| Declare and enter secrets in a trusted window | Main can only begin metadata; the owned secret window claims/submits/cancels; ordinary bodies and history hold references | `src/editor/main.tsx:201-209`; `src/secret-entry/main.tsx:6-30`; `src-tauri/src/lib.rs:33-105`; `src-tauri/src/secrets.rs:85-105,129-144,172-252`; isolation and secret native reports pass | ✓ VERIFIED |
| Exit and reopen the saved object and secret references | Native-test runs reopen the same file dataset and authenticate stored encrypted material | `src-tauri/src/secrets.rs:150-166`; automated reports `editor`, `secrets`, and `vault` pass; MANUAL-OFFLINE recorded matching default-release ID, revision and hash | ✓ VERIFIED |
| Competing clients update from one revision | Exactly one update wins, stale expected revision conflicts, and the losing draft/base remains | `src-tauri/src/sqlite.rs:166-170`; `revision_conflict.rs` named tests plus `conflict.json` native assertions pass | ✓ VERIFIED |

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
| --- | --- | --- | --- |
| 1 | A user can use the real default-build Tauri WebView2 offline, locate invalid JSON, save, fully exit, and reopen the identical object/body | ✓ VERIFIED | MANUAL-OFFLINE passed with network disconnected, clean cache, keyboard save, complete exit, matching object/revision/hash, Windows `Microsoft Windows NT 10.0.26200.0`, and WebView2 `152.0.4191.66` |
| 2 | Secrets are declared before first persistence, entered only in the owned trusted window, stored as references in ordinary bodies/history, and privileged calls from unauthorized windows are rejected | ✓ VERIFIED | `secrets.rs:85-105,172-252`, `lib.rs:33-105,114-129`, split capabilities, 23 denied caller/command cases in `isolation.json`, and EDGE-13..16 mappings |
| 3 | A Windows user-scoped vault root protects wrapped DEKs and contextual AEAD ciphertext, and failures close without partial plaintext/business state | ✓ VERIFIED | AES-256-GCM/AAD/nonce/storage and same-user native vault tests pass (`crypto.rs:5-38`, `vault.rs:70-118`, migration 0003); MANUAL-CROSS-USER recorded different-SID denial, owner readback, and cleanup |
| 4 | Each accepted save atomically publishes body, immutable revision, parent, hash, and redacted audit; injected faults/process kills reopen all-old or all-new business state | ✓ VERIFIED | One `BEGIN IMMEDIATE` transaction spans config, secret bindings, revision, audit, and commit (`sqlite.rs:140-200`); `crash.json` has 77 passing cases and explicitly sets `powerLossProof: false` |
| 5 | Two clients starting from the same revision produce one winner and one in-transaction conflict without overwriting the winner | ✓ VERIFIED | Transaction rereads expected revision and checks one CAS row (`sqlite.rs:166-170`); named Rust and native two-window conflict tests pass |
| 6 | All UIC-01 through UIC-37 are observed in the real default build with the required keyboard, copy, layout, focus, and error behavior | ✓ VERIFIED | All 37 rows are `passed` with structured observations in `native-acceptance.json`; 18 width/scaling measurements and 6 contrast measurements also passed |
| 7 | The default production executable excludes native-test commands, eval drivers, and fixture binaries, and evidence never represents process kill as power-loss proof | ✓ VERIFIED | `lib.rs:1-2,172-310`, `Cargo.toml` required feature, `security_inventory.rs:29-35`, `production-build.json:12-18`, and validator negative tests |
| 8 | All 22 EDGE IDs have executed positive/negative automated evidence with nonzero case counts and immutable report provenance | ✓ VERIFIED | Final verifier ran `node scripts/verify-evidence.mjs --final artifacts/phase-01`: 10 reports, 22 EDGE mappings, 37 UI mappings, pendingManual 0, phaseComplete true |

**Score:** 8/8 truths verified (0 present, behavior-unverified; all 41 manual observations recorded)

### Required Artifacts

| Artifact group | Expected | Status | Details |
| --- | --- | --- | --- |
| Desktop/editor (`package.json`, Vite/TS config, `src/editor/*`, local Monaco workers) | Substantive offline editor and UI state handling | ✓ VERIFIED | Local worker imports, validation, cleanup, IPC, save reducer, errors, and rendered real repository data are present and wired |
| Rust core (`domain.rs`, `application.rs`, `sqlite.rs`, migrations 0001/0002) | Validation, one writer, immutable revision/receipt, conflict and checked SQLite | ✓ VERIFIED | One bounded writer invokes repository transactions; connections enforce WAL/FULL/FK/busy timeout and SQLite 3.51.3 |
| Secret path (`secret-entry.html`, `src/secret-entry/*`, `secrets.rs`, `vault.rs`, `crypto.rs`, secret capability) | Owned private input, user vault root, AEAD, reference-only ordinary DTOs | ✓ VERIFIED | Files are substantive and connected through trusted Tauri commands to vault/crypto/repository |
| `src-tauri/migrations/0002_secret_bindings.sql` from 01-03 plan | Secret schema | ✓ VERIFIED AS SUPERSEDED PATH | Literal artifact query reports missing. `0002_operation_claims.sql` already occupies migration 0002; the implemented additive equivalent is substantive `0003_secret_bindings.sql:1-38`. This is a filename correction with the required schema, not a missing product capability. |
| Evidence gate (`verify-native.ps1`, `verify-evidence.mjs`, `security_inventory.rs`) | Fail-closed report, authority, canary, and provenance validation | ✓ VERIFIED | Current-source fingerprint, report hashes, process identity, exact cases, and negative controls are validated |
| `artifacts/phase-01/native-acceptance.json` and `measurements.json` | Runtime-generated real Windows observations | ✓ VERIFIED | All 41 observations are passed for the current production SHA; all 18 width/scaling rows and 6 contrast rows are recorded |

**Artifacts:** all functional artifact intents are implemented; the plan-level query reports 59/60 literal declarations because the secret migration was correctly added as 0003 instead of overwriting the already-applied 0002.

### Key Link Verification

The generic `verify.key-links` query reports false for these cross-language/path links because source files do not literally reference each other's filenames. Manual symbol tracing confirms the connections:

| From | To | Via | Status | Details |
| --- | --- | --- | --- | --- |
| `src/editor/main.tsx` | Rust application service | Tauri `invoke` → registered command → `ConfigService` | ✓ WIRED | `main.tsx:50-55,185-209`; `lib.rs:131-170`; `application.rs:96-123` |
| `application.rs` | `sqlite.rs` | `SqliteRepository` owned by the bounded writer | ✓ WIRED | `application.rs:1,21-52`; save commands call `save_checked`/`save_with_secrets`; `sqlite.rs:134-200` |
| `src/secret-entry/main.tsx` | `secrets.rs` | `claim_secret_request` / `submit_secret_save` / `cancel_secret_save` | ✓ WIRED | `src/secret-entry/main.tsx:10-28`; `lib.rs:85-105`; `secrets.rs:183-252` |
| `secrets.rs` | `vault.rs` | `RootProvisioner::load` before key preparation | ✓ WIRED | `secrets.rs:148-170,217-233`; `vault.rs:98-118` |
| `verify-native.ps1` | `verify-evidence.mjs` | machine-readable reports consumed by hash/case/provenance gate | ✓ WIRED | `automated-evidence.json` references 10 exact reports; validator lines 135-218 verify them against current source |
| `security_inventory.rs` | capabilities/command manifest | compile-time exact set comparison plus runtime isolation report | ✓ WIRED | `security_inventory.rs:11-35`; capability files contain only their exact command sets |

**Wiring:** 6/6 functional connections verified manually.

### Data-Flow Trace (Level 4)

| Artifact | Data variable | Source | Produces real data | Status |
| --- | --- | --- | --- | --- |
| Workbench config list/body | `spaces`, `configs`, `selected`, `body` | Tauri IPC → `ConfigService` → parameterized SQLx reads from file DB | Yes | ✓ FLOWING |
| Ordinary save result | `ConfigView` | UI request → authorized command → bounded writer → `BEGIN IMMEDIATE` transaction → committed response | Yes | ✓ FLOWING |
| Secret reference status | committed `ConfigView.body` | trusted window private input → native root/AEAD → atomic secret transaction → ordinary reference body | Yes; no plaintext returned | ✓ FLOWING |
| Outcome reconciliation | `ReadConfigResult.outcome` | correlation-bound audit receipt or guarded live registry; absence stays unknown | Yes | ✓ FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
| --- | --- | --- | --- |
| Current automated evidence remains tied to current source and all required executed cases | `node scripts/verify-evidence.mjs --automated-only artifacts/phase-01` | `automatedReports=10`, `edgeMappings=22`, `uiMappings=37`, `pendingManual=0`, `phaseComplete=false` | ✓ PASS |
| Evidence gate rejects missing mappings, zero tests, changed child reports, borrowed vault provenance, and premature final success | `node scripts/verify-evidence.test.mjs` | 6 passed, 0 failed, 0 skipped | ✓ PASS |
| Final phase evidence validates all manual acceptance and measurement gates | `node scripts/verify-evidence.mjs --final artifacts/phase-01` | `automatedReports=10`, `edgeMappings=22`, `uiMappings=37`, `pendingManual=0`, `phaseComplete=true` | ✓ PASS |

### Probe Execution

No conventional `scripts/**/tests/probe-*.sh` probe is declared. The phase's explicit evidence validator is the probe contract and passed in both automated-only and final modes.

### Requirements Coverage

| Requirement | Source plans | Description | Status | Evidence |
| --- | --- | --- | --- | --- |
| CORE-01 | 01-01, 01-04 | Unique JSON create and identical restart read | ✓ SATISFIED | Automated create/reopen and file DB tests pass; MANUAL-OFFLINE/default release observation passed |
| CORE-02 | 01-01, 01-02, 01-04 | Atomic body/revision/parent/hash/audit and failure/crash consistency | ✓ SATISFIED AUTOMATICALLY | Transaction trace plus 77-case crash bundle; bounded process kill is not power-loss proof |
| CORE-03 | 01-02, 01-04 | Stale expected revision rejected; losing draft retained | ✓ SATISFIED AUTOMATICALLY | CAS implementation, Rust concurrency test, native two-window conflict report |
| CORE-04 | 01-01, 01-04 | Real offline Tauri/Monaco and unauthorized WebView denial | ✓ SATISFIED | Local workers and native isolation pass; default-build offline/keyboard observation and all UIC rows passed |
| SAFE-01 | 01-03, 01-04 | First-persistence declaration, trusted input, references/history refusal | ✓ SATISFIED AUTOMATICALLY | Secret boundary tests and real native-test trusted-window/isolation reports pass |
| SAFE-02 | 01-03, 01-04 | User-scoped OS vault, wrapped DEK, nonce/AAD AEAD | ✓ SATISFIED | Native same-user vault and crypto evidence pass; MANUAL-CROSS-USER passed with owner readback and different-SID denial |
| SAFE-03 | 01-03, 01-04 | Explicit vault/auth failures, no plaintext fallback or partial output | ✓ SATISFIED AUTOMATICALLY | Port failures are labeled, authentication/tamper tests pass, business state/canary checks pass |

**Coverage:** 7/7 requirements are satisfied by automated evidence plus the completed default-build Windows observations. REQUIREMENTS.md maps no additional orphaned requirement to Phase 1.

### Prohibition Verification

| Prohibition | Status | Enforcement evidence |
| --- | --- | --- |
| PROH-01: Do not claim a new declaration removes prior plaintext/history exposure | ✓ VERIFIED | Historical plaintext scan/refusal in `sqlite.rs:64-80`; explicit UI copy at `main.tsx:34-35`; active secret-boundary tests |
| PROH-02: Do not present uncertain commits or simulated native checks as durable Windows success | ✓ VERIFIED | Unknown-outcome reducer/receipt checks; `crash.json` says `powerLossProof=false`; final validator rejects all pending observations |
| PROH-03: Do not expose reveal/copy/plaintext downgrade paths | ✓ VERIFIED | Split capabilities, private non-serializing input, exact production command inventory, canary scanner positive/clean controls |

### Test Quality Audit

| Test area | Linked requirements | Active evidence | Skipped/ignored | Circular | Assertion level | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| `persistence.rs`, `revision_conflict.rs` | CORE-01..03 | Named file-DB value and concurrent workflow assertions | 0 | No | Behavioral/value | ✓ STRONG |
| `crash_atomicity.rs` | CORE-02, SAFE-03 | 77 executed boundaries with reopened all-old/all-new snapshots | Default run has 0 because target is feature-gated; explicit native-test run executes it | No material circular oracle; expected error labels share the injected fault point, while independent snapshots prove atomicity | Behavioral | ✓ STRONG WITH DECLARED LIMIT |
| `secret_boundary.rs`, `crypto_fail_closed.rs` | SAFE-01..03 | History, lifecycle, tamper, nonce, budget, no-mutation assertions | 0 | No | Behavioral/value | ✓ STRONG |
| `windows_vault.rs` | SAFE-02 | 2 native tests explicitly run using `--ignored --test-threads=1` | Marked `#[ignore]` in default suite, then separately executed with 2/2 pass | No | Behavioral | ✓ EXECUTED EXPLICITLY |
| frontend reducer/validation tests | CORE-03/04 | 7 state transition and ordering tests | 0 | No | Behavioral | ✓ STRONG |
| `security_inventory.rs` and evidence gate tests | CORE-04, SAFE-01..03 | Exact authority sets, release exclusion, leak controls, six fail-closed negative cases | 0 | No | Value/behavioral | ✓ STRONG |

**Disabled tests on requirements:** 2 native vault tests are intentionally ignored in the default run and were explicitly executed; no requirement relies only on an unexecuted disabled test.  
**Circular patterns detected:** 0 blockers.  
**Insufficient assertions:** 0 blockers; controlled fault labels are supplemented by independent durable snapshot assertions.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
| --- | --- | --- | --- | --- |
| `src-tauri/src/vault.rs` | 85 | `CRED_PERSIST_LOCAL_MACHINE` requires platform-scope confirmation | ⚠️ Warning | Code and Microsoft API choice are present, but only a different-user Windows session proves the required user isolation in this environment |
| `artifacts/phase-01/production-build.json` | 14,17 | Dirty build identity; default executable not runtime-observed | ℹ️ Info | Accepted for this development evidence bundle; prevents interpreting the release build as manually accepted |

No unreferenced TBD/FIXME/XXX debt markers, placeholder implementations, disabled requirement-only tests, or production-reachable native-test commands were found.

### Decision Coverage

`check.decision-coverage-verify` reported 11/11 trackable CONTEXT.md decisions honored; no missing decisions. This is a non-blocking heuristic.

### Human Verification Required

None — all 41 manual rows are recorded as passed in `artifacts/phase-01/native-acceptance.json`, with the complete 18-row layout matrix and 6-row contrast matrix in `artifacts/phase-01/measurements.json`.

### Gaps Summary

No code implementation gap was found in the Phase 1 save, conflict, secret, crypto, vault, authority, or evidence-gate paths. The completed default-build Windows evidence now satisfies the phase contract: all 41 manual observations, 18 layout combinations, and 6 contrast measurements pass the final validator.

Later roadmap phases do not absorb these items. Phase 1 itself assigns the offline default-build, all UIC rows, cross-user vault scope, scaling, and contrast checks to plan 01-04, so none is deferred under Step 9b.

## Verification Metadata

**Verification approach:** Goal-backward from all five roadmap success criteria, consolidated PLAN must-haves, 22 EDGE IDs, 37 UIC IDs, and three prohibitions.  
**Must-haves source:** ROADMAP.md plus all four PLAN frontmatters.  
**Automated checks:** automated evidence validator passed; six evidence-gate negative tests passed; final validator passed with no pending manual rows.
**Human checks required:** 0 pending (41 exact observation rows completed and recorded).
**Evidence limits:** process-kill tests are not power-loss proof; injected vault failures are labeled port-injection; installation, signing, performance, REST, and MCP remain outside this phase.

---

_Verified: 2026-09-10T02:08:03Z_
_Verifier: the agent (gsd-verifier)_

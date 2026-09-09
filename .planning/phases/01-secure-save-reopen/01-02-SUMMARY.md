---
phase: 01-secure-save-reopen
plan: "02"
subsystem: persistence
tags: [sqlite, concurrency, recovery, native-tests]
requires:
  - phase: 01-01
    provides: Native JSON create/read with checked SQLite and initial receipts
provides:
  - Guarded immutable updates and real two-window stale revision conflicts
  - Exact durable operation outcomes and draft-preserving recovery
  - File database rollback, cancellation, contention and owned-process crash evidence
affects: [01-03, 01-04]
tech-stack:
  added: []
  patterns: [durable admission identity separate from outcome receipt, immutable submitted snapshot, owned-child crash barriers]
key-files:
  created: [src/editor/save-state.ts, src-tauri/tests/revision_conflict.rs, src-tauri/tests/crash_atomicity.rs, src-tauri/src/bin/crash_fixture.rs, src-tauri/migrations/0002_operation_claims.sql]
  modified: [src-tauri/src/application.rs, src-tauri/src/sqlite.rs, src-tauri/src/domain.rs, src-tauri/src/lib.rs, src/editor/main.tsx, scripts/verify-native.ps1]
key-decisions:
  - Admitted operation identities persist independently of committed receipts; identity presence never proves commit or rejection.
  - Receipt absence after registry eviction/restart remains unknown; actual committed receipts survive later writers.
  - Metadata claims survive unsuccessful business saves and are excluded from business old/new equality, but SQLite integrity checks include them.
  - Use 0003_secret_bindings.sql for the next additive migration because 0002_operation_claims.sql is now applied; never rewrite an applied migration.
requirements-completed: [CORE-02, CORE-03]
coverage:
  - id: immutable-conflicts
    description: Every accepted current-token update appends a revision and two stale UI callers produce one winner
    requirement: CORE-03
    verification:
      - kind: integration
        ref: cargo test --manifest-path src-tauri/Cargo.toml --locked --test revision_conflict
        status: pass
      - kind: automated_ui
        ref: scripts/verify-native.ps1 -Scenario conflict -NoBuild
        status: pass
    human_judgment: false
  - id: outcome-recovery
    description: Submitted draft/base remains intact until exact receipt reconciliation or explicit discard
    verification:
      - kind: unit
        ref: node --test src/editor/save-state.test.mjs
        status: pass
      - kind: automated_ui
        ref: scripts/verify-native.ps1 -Scenario outcomes -NoBuild
        status: pass
    human_judgment: false
  - id: crash-atomicity
    description: 28 rollback/kill boundaries plus 4 cancellation cases and 1 real lock case preserve complete business state
    requirement: CORE-02
    verification:
      - kind: integration
        ref: cargo test --manifest-path src-tauri/Cargo.toml --locked --features native-test --test crash_atomicity
        status: pass
      - kind: other
        ref: scripts/verify-native.ps1 -Scenario crash
        status: pass
    human_judgment: false
  - id: visual-acceptance
    description: Conflict/confirmation layout and genuine Windows visual acceptance
    verification: []
    human_judgment: true
    rationale: Automated DOM/state checks do not establish visual adequacy; plan 01-04 retains this gate.
duration: 51min elapsed across resumed execution
completed: 2026-09-09
status: complete
---

# Phase 1 Plan 2: Immutable updates, exact outcomes and crash recovery

**Users receive immutable revisions, retain a losing draft after a stale save, and reconcile lost responses using the exact committed operation receipt.**

## Performance

- Started: 2026-09-09T05:28:54Z; completed: 2026-09-09T06:19:46Z.
- Tasks: 3. Elapsed time includes interruption and recovery; no product performance claims.

## Accomplishments

- Updates validate before business-write admission, execute BEGIN IMMEDIATE, compare the current revision, check CAS affected rows and atomically append revision/hash/parent/audit.
- A bounded 256-record registry tracks live operations and evicts terminal records only. Owned submission work finishes tracking even when the caller cancels. Known rejection is published after rollback completion; unknown and reused identities remain conservative.
- Parameterized outcome reads bind dataset/workspace/config/correlation and recheck receipts under the status guard. A later writer with identical content cannot impersonate an earlier receipt.
- Immutable UI snapshots and result reducer prevent blind retry, preserve drafts and old bases, and require safe confirmation before conflict reread. Conflict dialogs omit save-and-continue.
- Feature-gated crash fixture and process ownership guard cover rollback, cancellation, hard process exit and real SQLite contention. Default/release production builds cannot enable test control paths.

## Task Commits

1. Task 1 RED `06e4fed`; implementation/native conflict proof `44353fe`.
2. Task 2 RED `e9cb863`; recovery implementation checkpoint `7c4d9ba`; resolved native-input regression `d5471fc`.
3. Task 3 RED `8fbd879`; crash matrix, durable admission identity and final regressions `89f1faa`.

## Verification

- File persistence: **4/4** tests passed; revision/outcome: **5/5** passed.
- State reducer: **5/5** passed.
- Crash integration: **3/3** tests passed, exercising **28** create/update boundary cases (14 injected failures, 14 owned-process kills), **4** transaction cancellation/reuse cases and **1** actual competing SQLite lock case.
- Runtime crash report: `artifacts/phase-01/crash.json`, timestamp 2026-09-09T06:18:57.1574634Z. Boundary batch 4388 ms; each child has a 10-second bound and the boundary batch a 60-second bound.
- Final rebuilt/fingerprinted native editor, conflict and outcomes runs passed: **3, 3 and 4 owned processes**, respectively. Editor requires 15 assertions; conflict independently counts two authorized update callers.
- Native executable SHA-256: `2641961BB691708137A96AE1A5255A6A8B6BC0063C1666B184706A1C5891CD34`.
- Source fingerprint: `34FAA582891D15CF4AB80A1B279614591DC7F9301E58CAE6079F1C96107F683B`.
- Crash test SHA-256: `D4096115D5B19B0A3D76778DCA13566F7DFBDE7129BA63210665ED78DD8DB1E2`; fixture SHA-256: `23C41E5E00DB79A0A1ADACD0316707988CA2F93C553D75CA7679EDD0B7F26F17`.
- Script fingerprints now include Rust tests, the crash test executable and child fixture; stale/missing artifacts fail closed. Evidence records must contain all three positive-count categories.
- `git diff --check` passed.

## Deviations from Plan

1. **[Rule 1 - Bug] Native EditContext readiness.** An intermittent driver failure escalated after bounded repairs, then resumed on user direction. Independent source inspection showed synchronization is triggered by cursor change rather than focus/render. Select first, then wait for actual synchronized text/selection. Rebuilt editor and subsequent unchanged-source regression passed. Full history: `01-02-REPAIR.md`.
2. **[Rule 2 - Missing protection] Durable rejected-operation replay defense.** A limited independent Rust review found that registry eviction/restart could forget previously admitted but rejected identities. Added metadata-only `0002_operation_claims.sql`, claimed through the same writer before validation. Restart/eviction replays are now rejected without turning identity presence into an outcome claim. Requests rejected before durable admission have not consumed a durable identity. Next secret migration must use number 0003.
3. **[Rule 2 - Missing bound] Sender-lock acquisition.** The ten-second admission deadline now also bounds waiting for the sender mutex, not just queue send.
4. **[Rule 3 - Verification tooling] Crash runner.** Added required-feature Cargo binary declaration and structured executable fingerprints; parser handles Rust harness text before evidence markers.

## Issues Encountered

Controlled response-loss injection is at the native IPC adapter: before application admission and after committed save. These tests do not claim actual transport failure. Write errors are injected; the busy lock and owned child termination are real. No actual disk-full volume or power-loss test was performed. All-old/all-new assertions concern business records, not independently committed metadata admission claims.

## User Setup Required

None for this plan. Windows cross-user, offline and visual acceptance remain plan 01-04 requirements.

## Next Phase Readiness

Ready for 01-03 trusted secret entry/native vault/AEAD. Add secret tables as **0003_secret_bindings.sql**, preserving both applied migrations. Extend the fault matrix for nonce reservations and encrypted business mutations. Full phase security and Windows acceptance are not certified by this plan.

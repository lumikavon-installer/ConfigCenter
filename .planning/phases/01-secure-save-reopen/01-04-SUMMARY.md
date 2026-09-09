---
phase: 01-secure-save-reopen
plan: "04"
subsystem: testing
tags: [native-windows, tauri, webview2, evidence, security]
requires:
  - phase: 01-03
    provides: Trusted secret entry, native vault persistence and encrypted atomic save
provides:
  - Current-build native evidence bundle with exact command, caller, canary and crash coverage
  - Default release build inventory excluding native-test controls
  - Reproducible manual acceptance checklist and different-user vault scope helper
affects: [phase-01-follow-up, phase-02]
actuals:
  tokens: 180
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns: [current-build evidence hashes, explicit manual-pending records, fail-closed evidence validation]
key-files:
  created: [scripts/verify-evidence.mjs, scripts/verify-evidence.test.mjs, scripts/verify-vault-scope.ps1, src-tauri/src/evidence.rs, src-tauri/tests/security_inventory.rs]
  modified: [scripts/verify-native.ps1, scripts/verify-tests.ps1, scripts/native-tracer.js, src-tauri/src/lib.rs, src/editor/main.tsx]
key-decisions:
  - User explicitly deferred the real Windows manual checkpoint; all 41 rows remain not-run and no pass is inferred.
  - Native process termination evidence is retained as bounded crash testing and is not described as power-loss proof.
  - Different-user vault evidence requires a separate Windows session; the helper never accepts or prints a password or secret.
patterns-established:
  - Every automated report carries a source identity, executable identity, provenance and positive case count.
  - Evidence validation rejects missing cases, changed child reports, borrowed provenance and pending final observations.
requirements-completed: []
coverage:
  - id: D1
    description: Native command and caller authority matrix, production test-control exclusion and current-build evidence.
    verification:
      - kind: automated_ui
        ref: scripts/verify-native.ps1 -Scenario isolation -NoBuild
        status: pass
      - kind: integration
        ref: scripts/verify-evidence.mjs --automated-only artifacts/phase-01
        status: pass
    human_judgment: false
  - id: D2
    description: Real default-build offline, visual, keyboard, contrast and different-user acceptance.
    verification: []
    human_judgment: true
    rationale: User explicitly chose to defer these observations; the evidence bundle retains 41 not-run rows.
duration: Not measured across interrupted sessions
completed: 2026-09-09
status: halted
---

# Phase 1 Plan 4: Native evidence and acceptance checkpoint

**Current-build native authority, crash and output evidence is assembled; real Windows acceptance remains explicitly deferred by user choice.**

## Accomplishments

- Rebuilt and verified the default release without native-test controls, then rebuilt the native test binary and ran the crash, isolation, editor, conflict, outcome and secret-state scenarios against the current source fingerprint.
- Passed 25 Rust tests, 2 native vault tests and 7 frontend tests. The crash matrix passed with 28 ordinary, 44 secret-boundary, 4 cancellation and 1 real SQLite-busy case. Six negative evidence-gate tests passed.
- Generated an evidence bundle covering 10 reports, all 22 EDGE IDs and all 37 UIC IDs, with exact executed case descriptors, report hashes, native WebView2 version, SQLite facts and provenance distinctions.
- Added a different-user Credential Manager helper that creates only a random `xyz.131494.configcenter/test/<32 hex>` target and requires an actual second Windows user for the denial observation.

## Verification

- `node scripts/verify-evidence.mjs --automated-only artifacts/phase-01` passes with `automated-passed-manual-pending` and `pendingManual: 41`.
- `node scripts/verify-evidence.test.mjs` passes all 6 negative cases.
- `node scripts/verify-evidence.mjs --final artifacts/phase-01` intentionally fails until the 41 real observations are recorded.

## Deferred checkpoint

The user explicitly requested skipping the blocking human verification and plans to revise it later. The following remain `not-run`: UIC-01 through UIC-37, offline default-build behavior, different-user vault denial/readback/cleanup, scaling/layout/keyboard measurements and contrast measurements. No Phase 1 requirement is marked complete from this plan, and no Phase 1 completion claim is made.

## Commits

- `58178fc` — automated native evidence, authority inventory, canary/crash gates and vault scope helper.
- `09e308e` — state checkpoint recording the deferred human gate.

## Next Phase Readiness

The implementation and automated evidence are available for later revision. Phase 1 remains in progress with a halted plan until the user supplies actual observations and reruns the final evidence command. Existing `.hallmark/`, `PROMPT.md` and `docs/` work remains untouched.

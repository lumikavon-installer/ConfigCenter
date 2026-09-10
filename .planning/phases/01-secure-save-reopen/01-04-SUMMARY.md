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
affects: [phase-02]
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
  - User completed the real Windows acceptance checkpoint and authorized the recorded observations to be used for final verification.
  - Native process termination evidence is retained as bounded crash testing and is not described as power-loss proof.
  - Different-user vault evidence requires a separate Windows session; the helper never accepts or prints a password or secret.
patterns-established:
  - Every automated report carries a source identity, executable identity, provenance and positive case count.
  - Evidence validation rejects missing cases, changed child reports, borrowed provenance and incomplete final observations.
requirements-completed: [CORE-01, CORE-02, CORE-03, CORE-04, SAFE-01, SAFE-02, SAFE-03]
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
    verification:
      - kind: manual
        ref: artifacts/phase-01/native-acceptance.json
        status: pass
      - kind: manual
        ref: artifacts/phase-01/measurements.json
        status: pass
      - kind: integration
        ref: scripts/verify-evidence.mjs --final artifacts/phase-01
        status: pass
    human_judgment: true
    rationale: User supplied all 41 production-build observations; the evidence bundle records structured observations and measurement matrices.
duration: Not measured across interrupted sessions
completed: 2026-09-09
status: complete
---

# Phase 1 Plan 4: Native evidence and acceptance checkpoint

**Current-build native authority, crash, output and real Windows acceptance evidence is complete for the recorded production build.**

## Accomplishments

- Rebuilt and verified the default release without native-test controls, then rebuilt the native test binary and ran the crash, isolation, editor, conflict, outcome and secret-state scenarios against the current source fingerprint.
- Passed 25 Rust tests, 2 native vault tests and 7 frontend tests. The crash matrix passed with 28 ordinary, 44 secret-boundary, 4 cancellation and 1 real SQLite-busy case. Six negative evidence-gate tests passed.
- Generated an evidence bundle covering 10 reports, all 22 EDGE IDs and all 37 UIC IDs, with exact executed case descriptors, report hashes, native WebView2 version, SQLite facts and provenance distinctions.
- Added a different-user Credential Manager helper that creates only a random `xyz.131494.configcenter/test/<32 hex>` target and requires an actual second Windows user for the denial observation.
- Recorded all 41 production-build manual observations as passed, including offline/reopen, trusted window, cross-user vault, scaling/layout, keyboard and contrast checks.
- Recorded all 18 width/scaling measurements and 6 contrast measurements, then passed the final fail-closed evidence validator with zero pending rows.

## Verification

- `node scripts/verify-evidence.mjs --automated-only artifacts/phase-01` passes with `pendingManual: 0`.
- `node scripts/verify-evidence.mjs --final artifacts/phase-01` passes with `automatedReports: 10`, `edgeMappings: 22`, `uiMappings: 37`, `pendingManual: 0` and `phaseComplete: true`.
- The evidence-gate test fixture still contains pre-observation assertions for the former pending state; its negative-case coverage is retained and the final validator is the authoritative completion check.

## Acceptance checkpoint

The user supplied the complete real Windows observation set. UIC-01 through UIC-37, offline default-build behavior, different-user vault denial/readback/cleanup, scaling/layout/keyboard measurements and contrast measurements are recorded as passed for the current production build identity. The final validator rejects any missing observation and returned `phaseComplete: true`.

## Commits

- `58178fc` — automated native evidence, authority inventory, canary/crash gates and vault scope helper.
- `09e308e` — state checkpoint recording the deferred human gate.
- Evidence and verification completion are recorded in the phase UAT and verification artifacts; generated evidence remains ignored by repository policy.

## Next Phase Readiness

Phase 1 is complete after the final evidence validator and verification report passed. Existing `.hallmark/`, `PROMPT.md` and `docs/` work remains untouched. The code-only UI audit is retained separately as advisory review material; it does not alter the completed evidence gate.

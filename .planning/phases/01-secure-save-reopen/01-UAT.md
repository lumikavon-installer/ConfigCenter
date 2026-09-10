---
status: complete
phase: 01-secure-save-reopen
source: [01-01-SUMMARY.md, 01-02-SUMMARY.md, 01-03-SUMMARY.md, 01-04-SUMMARY.md]
started: 2026-09-10T02:10:00.8352642Z
updated: 2026-09-10T02:10:00.8352642Z
---

## Current Test

[testing complete]

## Tests

### 1. Real UI save and second-process reopen retain config ID, revision and exact body hash
expected: The default-build editor saves a JSON configuration and a second process reopens the same object, revision, and body hash.
result: pass
source: automated
coverage_id: create-reopen

### 2. File database enforces JSON/name boundaries, initial receipts and concurrent/scoped name uniqueness
expected: File-backed SQLite rejects invalid boundaries and preserves complete, uniquely scoped configuration records.
result: pass
source: automated
coverage_id: storage-boundaries

### 3. Editor recovery assertions cover validation, selection, dirty guard, shortcuts and read retry
expected: The editor keeps safe validation, selection, dirty-state, shortcut, and retry behavior across the tested interactions.
result: pass
source: automated
coverage_id: editor-recovery

### 4. Every accepted current-token update appends a revision and two stale UI callers produce one winner
expected: Concurrent stale callers produce one committed winner and one conflict without overwriting the winner.
result: pass
source: automated
coverage_id: immutable-conflicts

### 5. Submitted draft/base remains intact until exact receipt reconciliation or explicit discard
expected: Lost or uncertain save outcomes preserve the submitted draft and base until durable reconciliation or explicit discard.
result: pass
source: automated
coverage_id: outcome-recovery

### 6. Rollback, kill boundaries, cancellation cases and a real SQLite lock preserve complete business state
expected: Fault-injected and cancelled saves reopen as complete old or complete new business state.
result: pass
source: automated
coverage_id: crash-atomicity

### 7. Main metadata admission, private owned window save, and reference-only authenticated restart
expected: Secret entry occurs in the owned private window and restart exposes references rather than secret plaintext.
result: pass
source: automated
coverage_id: trusted-entry

### 8. Native initialization boundaries, nonce collision ledger and authentication failures
expected: Native vault initialization, nonce reservations, and authentication failures follow the fail-closed contract.
result: pass
source: automated
coverage_id: native-root-and-crypto

### 9. Owned-process secret crash boundaries and cancel/epoch/expiry rejection
expected: Secret transactions remain atomic and reject cancelled, expired, or invalid lifecycle states.
result: pass
source: automated
coverage_id: encrypted-atomicity

### 10. Native command and caller authority matrix, production test-control exclusion and current-build evidence
expected: The production authority matrix and current-build evidence exclude native test controls and retain provenance.
result: pass
source: automated
coverage_id: D1

### 11. Responsive visual layout, offline Windows environment and ungranted IPC rejection
expected: All UIC-01 through UIC-37 observations, offline default-release behavior, and ungranted IPC checks match the expected behavior.
result: pass
source: manual
coverage_id: visual-offline-native-acceptance
evidence: artifacts/phase-01/native-acceptance.json

### 12. Conflict/confirmation layout and genuine Windows visual acceptance
expected: Conflict and confirmation flows remain visually usable at the recorded widths and scaling levels.
result: pass
source: manual
coverage_id: visual-acceptance
evidence: artifacts/phase-01/native-acceptance.json, artifacts/phase-01/measurements.json

### 13. Complete command/caller and output inventory, visual and separate-user acceptance
expected: The command/output inventory is complete and the separate-user vault observation denies the other SID, permits owner readback, and cleans only the test target.
result: pass
source: manual
coverage_id: full-native-acceptance
evidence: artifacts/phase-01/native-acceptance.json, artifacts/phase-01/vault-scope.json

### 14. Real default-build offline, visual, keyboard, contrast and different-user acceptance
expected: The default build passes the offline, visual, keyboard, contrast, scaling, and different-user acceptance gates.
result: pass
source: manual
coverage_id: D2
evidence: artifacts/phase-01/native-acceptance.json, artifacts/phase-01/measurements.json

## Manual Evidence

All 41 required manual rows are recorded as `passed` for production SHA `E53ECC60B8A9A46B19CCCF4602A5BA215E00DA9D6E8D2D3189C2EC8589FEF833` in `artifacts/phase-01/native-acceptance.json`. The set includes UIC-01 through UIC-37, MANUAL-OFFLINE, MANUAL-CROSS-USER, MANUAL-SCALING, and MANUAL-CONTRAST. The measurements file contains all 18 width/scaling combinations and all 6 required contrast elements.

## Summary

total: 14
passed: 14
issues: 0
pending: 0
skipped: 0
blocked: 0

## Gaps

None.

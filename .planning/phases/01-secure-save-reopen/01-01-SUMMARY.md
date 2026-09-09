---
phase: 01-secure-save-reopen
plan: "01"
subsystem: desktop
tags: [tauri, monaco, sqlite, rust, windows]
requires: []
provides:
  - Real desktop JSON create/read/reopen with exact-byte immutable initial revision and receipt
  - Offline bundled editor with safe diagnostics, dirty confirmation and read retry
affects: [01-02, 01-03, 01-04]
tech-stack:
  added: [Tauri 2.11.5, Monaco 0.56.0, SQLx 0.9.0, SQLite 3.51.3, Rust 1.94.0]
  patterns: [single writer queue, restricted IPC, source-fingerprinted native test executable]
key-files:
  created: [src-tauri/src/application.rs, src-tauri/src/sqlite.rs, src-tauri/src/domain.rs, src-tauri/migrations/0001_secure_save.sql, src/editor/main.tsx, scripts/verify-native.ps1]
  modified: [src-tauri/capabilities/main.json, src/editor/tokens.css, scripts/native-tracer.js]
key-decisions:
  - Native driver activates real DOM handlers in owned WebView2 processes; test controls are feature gated and prohibited in release builds.
  - Adapter read failure is explicitly injected in editor tests and is not a real disk failure claim.
  - DOMPurify override 3.4.13 fixes the audited transitive advisory without changing pinned Monaco.
requirements-completed: [CORE-01, CORE-02, CORE-04]
coverage:
  - id: create-reopen
    description: Real UI save and second-process reopen retain config ID, revision and exact body hash
    requirement: CORE-01
    verification:
      - kind: e2e
        ref: powershell -NoProfile -File scripts/verify-native.ps1 -Scenario editor -NoBuild
        status: pass
    human_judgment: false
  - id: storage-boundaries
    description: File database enforces JSON/name boundaries, initial receipts and concurrent/scoped name uniqueness
    verification:
      - kind: integration
        ref: cargo test --manifest-path src-tauri/Cargo.toml --locked --test persistence
        status: pass
    human_judgment: false
  - id: editor-recovery
    description: Fifteen real WebView interaction assertions cover validation, selection, dirty guard, shortcuts and injected read retry
    verification:
      - kind: automated_ui
        ref: scripts/verify-native.ps1 -Scenario editor -NoBuild
        status: pass
    human_judgment: false
  - id: visual-offline-native-acceptance
    description: Responsive visual layout, offline Windows environment and ungranted IPC rejection require remaining plan 01-04 verification
    verification: []
    human_judgment: true
    rationale: Native scripted DOM checks do not establish visual measurements, OS offline configuration, or the full security matrix.
duration: "23h 24m elapsed across interrupted sessions; not active-work time"
completed: 2026-09-09
status: complete
---

# Phase 1 Plan 1: Native JSON save and editor recovery

**A real Tauri/WebView2 editor saves JSON into checked file SQLite and reopens the same object in a new process.**

## Performance

- Started: 2026-09-08T06:01:15Z (first task test commit).
- Completed: 2026-09-09T05:24:46Z (implementation commit).
- Tasks: 2.
- Elapsed includes interrupted sessions; no performance-target claims.

## Accomplishments

- Pinned dependency preflight and lockfiles, local Monaco workers, restricted commands and runtime caller identity checks.
- Single bounded writer; connection-by-connection WAL/FULL/FK/busy-timeout and SQLite version/source checks; exact body, initial revision/hash and safe receipt commit atomically.
- Accessible editor/list/problems UI, dirty close/switch confirmation with safe focus, read retry, stale worker-result protection and same-object model reset.

## Task Commits

1. Task 1 RED: `6fc51cd`, `b22d367`; GREEN: `0801e89`.
2. Task 2 RED: `9299041`; GREEN and native recovery coverage: `abf44cc`.

## Verification

- `cargo test --manifest-path src-tauri/Cargo.toml --locked --test persistence`: **4 passed**, including byte/depth/Unicode/JSON root boundaries, create/reopen/receipt, concurrent duplicate creation and cross-workspace same names.
- Full frontend/native build followed by `scripts/verify-native.ps1 -Scenario editor`: passed.
- Same-source `-Scenario editor -NoBuild`: passed again, **3 owned processes**, 1 tracer create, second-process reopen, **15 required editor assertions**. Script rejects missing assertions and stale/mismatched build fingerprints.
- Last run timestamp: 2026-09-09T05:24:31.6818286Z.
- Native executable SHA-256: `64C5B8FF6E586C53CBB180281A2D4AC5D97D0E95816C9C566D2110EDEEEE87DD`.
- Source fingerprint: `AB00D971342C11E05BB56DEED40861D20A02881ED99033C076177C232CBC447B`.
- Generated evidence: `artifacts/phase-01/editor.json`, per-run reports and `native-build.json` (ignored runtime artifacts).
- Earlier Task 1 dev CLI tracer succeeded; this closeout additionally verifies rebuilt bundled local assets.
- `git diff --check`: passed.

## Decisions Made

Ordinary unknown IPC outcomes remain conservatively unresolved until plan 01-02 implements durable correlation reconciliation. Update explicitly remains unsupported in this initial slice. Secret input is not implemented or advertised as available here.

## Deviations from Plan

1. **[Rule 3 - Blocker] Registry/mirror compatibility.** Official registry/archive provenance replaced failing mirror/API routes; Rust download used a process-scoped official server override. No global environment change.
2. **[Rule 2 - Security] Transitive DOMPurify advisory.** Exact audited 3.4.13 override; dependency audit reported zero vulnerabilities during Task 1.
3. **[Rule 1 - Bug] Native editor scheduling.** Bounded JSON language registration, stale rejection guard, React render waits and native EditContext selection waits removed demonstrated test/worker races. Monaco's read-only auxiliary textarea is not the input target; driver dispatches paste through its real native edit context.
4. **[Rule 1 - Bug] Same-object reread.** Explicit editor epoch remounts the model after confirmed reread, preventing retained unsaved model contents.

Total: four bounded fixes. Production scope remains this slice. Synthetic DOM events and injected adapter failure are explicitly distinguished from human input or real disk failure.

## Issues Encountered

Native driver initially failed on unsupported execCommand input and incorrect textarea target. Replaced with the actual Monaco input event target; final rebuilt and fingerprint-checked runs passed. A bounded read-only review did not return before interruption and is not counted as a clean independent review.

## User Setup Required

None for the implemented slice. Plan 01-04 still includes genuine Windows/human acceptance.

## Next Phase Readiness

Ready for 01-02: immutable updates, revision conflicts, exact outcome receipts and crash tests. Full CORE-02 and Phase 1 security/Windows acceptance remain dependent on later plans; this summary does not certify them complete.

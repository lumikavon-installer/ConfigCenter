---
phase: 01-secure-save-reopen
plan: "03"
subsystem: secrets
tags: [windows-vault, aead, sqlite, trusted-webview]
requires:
  - phase: 01-02
    provides: Single writer, immutable revisions and exact operation receipts
provides:
  - Independent request-bound secret entry and reference-only ordinary configuration
  - Native root reuse, authenticated workspace keys and durable nonce reservations
  - Atomic encrypted save, historical plaintext refusal and lifecycle failure handling
affects: [01-04]
tech-stack:
  added: [windows 0.62.2, aes-gcm 0.11.1, zeroize 1.9.0]
  patterns: [native root single-flight, reserve-before-encrypt, private zeroizing input]
key-files:
  created: [secret-entry.html, src/secret-entry/main.tsx, src-tauri/src/vault.rs, src-tauri/src/crypto.rs, src-tauri/src/secrets.rs, src-tauri/migrations/0003_secret_bindings.sql, src-tauri/capabilities/secret-entry.json]
  modified: [src-tauri/src/application.rs, src-tauri/src/sqlite.rs, src-tauri/src/lib.rs, src/editor/main.tsx, scripts/verify-native.ps1]
key-decisions:
  - Preserve applied migrations; secret tables use additive migration 0003.
  - Root and nonce safety metadata can survive failed business saves; never recycle it.
  - Native vault success and injected locked/denied/unavailable/cancelled outcomes have distinct provenance.
requirements-completed: [SAFE-01, SAFE-02, SAFE-03]
coverage:
  - id: trusted-entry
    description: Main metadata admission, private owned window save, reference-only authenticated restart
    verification:
      - kind: automated_ui
        ref: scripts/verify-native.ps1 -Scenario secrets
        status: pass
      - kind: automated_ui
        ref: scripts/verify-native.ps1 -Scenario secret-states
        status: pass
    human_judgment: false
  - id: native-root-and-crypto
    description: Native initialization boundaries, nonce collision ledger and authentication failures
    verification:
      - kind: integration
        ref: src-tauri/tests/windows_vault.rs (explicit --ignored execution)
        status: pass
      - kind: integration
        ref: src-tauri/tests/crypto_fail_closed.rs
        status: pass
      - kind: integration
        ref: src-tauri/tests/secret_boundary.rs
        status: pass
    human_judgment: false
  - id: encrypted-atomicity
    description: Owned-process secret crash boundaries and cancel/epoch/expiry rejection
    verification:
      - kind: integration
        ref: scripts/verify-native.ps1 -Scenario crash
        status: pass
      - kind: unit
        ref: src-tauri/src/secrets.rs#cancel_epoch_and_expiry_rechecked_after_crypto_before_business_commit
        status: pass
    human_judgment: false
  - id: full-native-acceptance
    description: Complete command/caller and output inventory, visual and separate-user acceptance
    verification: []
    human_judgment: true
    rationale: Plan 01-04 owns complete coverage reconciliation and real default-build manual observations.
duration: Not measured across interrupted sessions
completed: 2026-09-09
status: complete
---

# Phase 1 Plan 3: Trusted secret persistence Summary

**Secrets enter through a separate owned WebView, commit as authenticated ciphertext plus immutable references, and authenticate internally on restart using the same native root.**

## Accomplishments

- Main receives only frozen metadata and the final ordinary configuration. Private inputs lack Debug/Serialize, clear on drop, and have no reveal/copy/read-old command. Capabilities and runtime HWND/origin checks protect claim/submit/cancel.
- Native Credential Manager root provisioning reads before creating, reuses valid orphan roots, refuses malformed or missing referenced roots, and single-flights initialization. Root/DEK/plaintext buffers and prepared ciphertext clear on drop; this is not a memory-forensics guarantee.
- Durable nonce reservations precede AEAD in actual root or DEK domains. Foreign keys bind envelopes to their reservations. One SQLite transaction publishes keysets, ciphertext, bindings, body, revision and audit; stale/cancelled/expired work cannot publish partial business state.
- Exact RFC6901 declarations, array append, all retained history checks, 64-field limits, UTF-8 value limits and a global prepared-byte budget enforce first-persistence secrecy. Ordinary edits preserve existing reference identity and location.

## Task Commits

- RED native root contract: `78c4433`; RED contextual authentication: `8853004`; RED declaration/history contract: `d72e5cb`.
- Trusted entry and encrypted persistence: `cf27a91`.
- Lifecycle, UI states, native vault, authentication and crash regression closure: `9bd9e62`.

## Verification

- Crypto tests: **4 passed**; secret boundary tests: **7 passed**. Coverage includes wrong valid root, damaged wrapped DEK and one damaged field among multiple fields, repeated authentication refusal without business mutation, UTF-8 65536/65537-byte boundary, 65 declarations, 64 live requests, aggregate budget refusal and repeated cancellation.
- Explicit ignored native vault suite: **2 passed, 0 ignored in that execution**. Concurrent requests exercise read/write/readback/pre-first-nonce-SQL stages for same and different workspaces (**8 combinations**), one native root write, authenticated reopen and owned credential cleanup. At pre-SQL, the second request waits for authoritative writer admission, not the root mutex.
- Service lifecycle unit test: **3 race cases** (cancel, epoch and expiry) paused during nonce preparation; ordinary persistence **4** and revision/outcome **5** tests passed.
- Rebuilt current-source native secrets: **4 owned processes**; secret states: **8 owned processes**, including four explicitly port-injected vault errors. Real native Credential Manager supplies successful persistence/reopen.
- Rebuilt crash suite: **28 ordinary + 44 secret boundary cases**, **4 cancellation cases**, **1 real SQLite lock**. Secret cases include root-only and nonce-only durable safety metadata; all business records remain all-old/all-new. Reports are in `artifacts/phase-01` and contain exact source/executable fingerprints.
- Editor/conflict/unknown-outcome native regression passed before the final test-only additions and ciphertext-drop hardening; final phase evidence must rerun these against its final build.

## Deviations and Review Corrections

- Migration number is **0003**, because 0002 already records operation claims. No applied migration was rewritten.
- Review corrected busy-session eviction, cancel-RPC busy recovery, owner HWND comparisons, claim-failure cancellation, callback ownership, sender-lock deadlines, and expiry/epoch checks after awaited winner lookup and before commit.
- Startup authentication failures now preserve a redacted failure state and permit safe exit instead of panicking. No replacement root or plaintext downgrade is attempted.
- Ciphertext cleanup was added for the plan's buffer-lifecycle contract; ciphertext was already encrypted and this was not evidence of a plaintext leak.

## Issues and Evidence Boundaries

No power-loss, cross-user OS, offline default-build, scaling/contrast, signing, installation or future REST/MCP claim is made. A complete per-ID command/caller/output inventory remains 01-04 work. Root/DEK RNG failure paths return redacted errors; injected RNG failure currently exercises the nonce source. Lifecycle races pause during preparation; this does not alone prove every queued-commit scheduling permutation. Native read/write/readback errors simulated through ports remain labeled port-injection.

## Next Plan Readiness

Continue 01-04 automated authority/output coverage, then its blocking-human Windows acceptance checkpoint. Shared requirement IDs remain pending until that plan and phase verification finish.

## Self-Check: PASSED

Created files exist; task commits and positive-count test results were checked. Phase completion remains pending.

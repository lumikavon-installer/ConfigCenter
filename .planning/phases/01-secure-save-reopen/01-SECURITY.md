---
phase: "01"
slug: "secure-save-reopen"
status: verified
threats_open: 0
asvs_level: 1
created: "2026-09-09"
---

# Phase 01 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| WebView to Rust | IPC callers and request DTOs are untrusted until runtime and capability checks pass. | Configuration metadata, bounded editor input, secret-entry requests |
| Rust to local SQLite | A single writer owns short transactions and exposes only committed state. | Revisions, hashes, audit receipts, encrypted bindings |
| Build registry to executable | Dependency and build scripts are an integrity boundary. | Package metadata, checksums, build inputs |
| Owner OS session to another user | Native vault scope is bound to the owning Windows identity. | Root-key target, owner/other-user access result |

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-01-01 | S/E | IPC | high | mitigate | Explicit capability grants plus runtime HWND/label/origin checks; negative invoke evidence in `artifacts/phase-01/isolation.json`. | closed |
| T-01-02 | T/R | create transaction | high | mitigate | Revision, hash, and audit are written in one transaction and success is commit-only; `src-tauri/src/sqlite.rs:140-200`. | closed |
| T-01-03 | I | logs/DTO | high | mitigate | Allowlisted DTO/error fields reject secret values and canary scans cover exits; `src-tauri/src/domain.rs:4-28,53-90,114-151`. | closed |
| T-01-04 | D | parser/writer | medium | mitigate | Byte/depth limits, bounded writer queue, admission deadlines, and checked busy timeout; `src-tauri/src/application.rs:27-45,77-94`. | closed |
| T-01-SC | T | npm/cargo scripts | high | mitigate | Exact-version provenance, checksum, and script preflight; `artifacts/phase-01/dependency-preflight.json:339`. | closed |
| T-02-01 | T | save_checked | high | mitigate | In-transaction expected-revision check and one-row CAS; race test and conflict evidence pass. | closed |
| T-02-02 | R | save response/audit | high | mitigate | Durable scoped receipt plus pending, terminal, and unknown outcome states; `src-tauri/src/sqlite.rs:185-204`, `src-tauri/src/application.rs:123-136`. | closed |
| T-02-03 | D | writer/transaction | medium | mitigate | Queue/deadline bounds, rollback, cancellation recovery, and real busy-lock test. | closed |
| T-02-04 | I | errors/crash harness | high | mitigate | Error DTO excludes submitted body/source snippets; isolated owned crash fixture scans output for canaries. | closed |
| T-03-01 | S/E | secret request | high | mitigate | Runtime identity, capability separation, and immutable request binding; `src-tauri/src/lib.rs:36-74`. | closed |
| T-03-02 | I | main/history/WAL | high | mitigate | Ordinary DTOs expose SecretRef only; historical promotion is refused and canary tests pass. | closed |
| T-03-03 | T | AEAD/keysets | high | mitigate | Contextual AAD, durable nonce reservation, and root/DEK domain uniqueness; `src-tauri/src/crypto.rs:10-38`. | closed |
| T-03-04 | T/R | vault/SQLite boundary | high | mitigate | Exclusive dataset ownership, root-target single-flight, orphan reuse, and authenticated restart checks. | closed |
| T-03-05 | D | secret requests | medium | mitigate | TTL/count/byte/queue budgets and zeroizing expiry; `src-tauri/src/secrets.rs:135-138,179-181,213-222`. | closed |
| T-03-06 | I | compromised same-user OS | low | accept | The phase explicitly excludes an attacker controlling the user session, administrator/debugger, or kernel; no defense is claimed for that model. | closed — accepted risk |
| T-03-SC | T | cargo packages/build scripts | high | mitigate | Exact official provenance, checksum, and script preflight; `artifacts/phase-01/dependency-preflight-secrets.json:6-32`. | closed |
| T-04-01 | E | native test hooks | high | mitigate | Feature-only driver and default command/grant inventory; production build scan passed. | closed |
| T-04-02 | I | all current exits | high | mitigate | UTF-8/UTF-16/escaped canary scanner and clean/known-bad controls; `src-tauri/src/evidence.rs:3-14`. | closed |
| T-04-03 | R | evidence report | high | mitigate | Build identity, positive counts, and manual provenance checks; final validator returned `passed` with zero pending rows. | closed |
| T-04-04 | S | OS vault session | high | mitigate | Different-SID denial, owner readback, and cleanup are recorded in `native-acceptance.json:468-483`. | closed |

*Status: open · closed · closed — accepted risk*
*Only open threats at or above `workflow.security_block_on` count toward `threats_open`; the gate is high for this project.*

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-01 | T-03-06 | Same-user/admin/debugger/kernel control is outside the Phase 1 threat model and cannot be treated as protected by these controls. | project owner | 2026-09-09 |

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-09-10 | 20 | 20 | 0 | gsd-security-auditor + orchestrator |

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-09-10

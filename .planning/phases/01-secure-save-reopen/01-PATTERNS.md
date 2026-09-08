# Phase 1: 安全保存与重启读取 - Pattern Map

**Mapped:** 2026-09-08
**Files classified:** 39 proposed files
**Implementation analogs found:** 0 / 39
**Coverage:** exact 0; role-match 0; no analog 39.

## Evidence and Scope

The pattern mapper read 01-CONTEXT.md and 01-RESEARCH.md completely. Paths below are proposed files to create, not existing APIs; the planner may consolidate or rename them while retaining responsibilities.

Graph-first search_graph(project="D:/Desktop/ConfigCenter", query="save configuration sqlite editor") returned zero results; index completeness was not established. Separately git ls-files showed only planning documents and AGENTS.md; docs/ is untracked, and .codex/skills and .agents/skills do not exist. There is no eligible tracked production implementation analog. The prototype is a design reference under D-10, not reusable React/Tauri/DB/vault/native-test code. Do not stage or modify it merely to make it eligible.

The mapper's available Write tool returned no connected device. It returned the substantive report inline; the parent persisted this report through the project-authorized apply_patch tool.

## File Classification

Every row has Closest Analog: none; Match Quality: no analog. Research references mean 01-RESEARCH.md; they are design sources, not implementation excerpts.

| Proposed file | Role | Data flow | Design source |
|---|---|---|---|
| package.json | config | batch | Research 93–122 |
| package-lock.json | config | batch | Research 120; npm-generated |
| rust-toolchain.toml | config | batch | Research 115,329–340 |
| vite.config.ts | config | transform | Research 172,231; separate entries/workers |
| tsconfig.json | config | batch | Research 101–107 |
| index.html | component | event-driven | Research 172; ordinary entry |
| secret-entry.html | component | event-driven | Research 197–203; trusted entry |
| src/editor/main.tsx | component | event-driven | Research 172 |
| src/editor/Workbench.tsx | component | request-response | D-01–04,D-10; UI-SPEC |
| src/editor/JsonEditor.tsx | component | event-driven | Research 219–221,231; UI-SPEC |
| src/editor/monaco.ts | utility | event-driven | Research 231 |
| src/editor/tokens.css | config | transform | D-10; UI-SPEC |
| src/secret-entry/main.tsx | component | event-driven | Research 197–203 |
| src/secret-entry/SecretEntry.tsx | component | request-response | Research 197–203; UI-SPEC |
| src/shared/contracts.ts | model | request-response | D-09; safe DTO only |
| src-tauri/Cargo.toml | config | batch | Research 93–122 |
| src-tauri/Cargo.lock | config | batch | Research 120; Cargo-generated |
| src-tauri/build.rs | config | batch | Research 199; AppManifest |
| src-tauri/tauri.conf.json | config | event-driven | Research 197–203,284 |
| src-tauri/capabilities/main.json | config | request-response | Research 199–201 |
| src-tauri/capabilities/secret-entry.json | config | request-response | Research 199–201 |
| src-tauri/permissions/commands.toml | config | request-response | Research 199–201 |
| src-tauri/src/main.rs | controller | event-driven | Research 114,184 |
| src-tauri/src/lib.rs | provider | event-driven | Research 51–62,184 |
| src-tauri/src/domain/mod.rs | model | transform | Research 173,203,219–221 |
| src-tauri/src/application/mod.rs | service | CRUD | Research 174,180–221 |
| src-tauri/src/adapters/tauri_ipc/mod.rs | controller | request-response | Research 175,197–203 |
| src-tauri/src/infrastructure/sqlite/mod.rs | service | CRUD/file-I/O | Research 176,180–195 |
| src-tauri/src/infrastructure/vault/mod.rs | service | request-response | Research 205–211 |
| src-tauri/src/infrastructure/crypto/mod.rs | utility | transform | Research 213–217 |
| src-tauri/migrations/0001_secure_save.sql | migration | batch/CRUD | Research 180–195,203,209,217 |
| src-tauri/tests/persistence.rs | test | file-I/O | Research 281 |
| src-tauri/tests/crash_atomicity.rs | test | event-driven/file-I/O | Research 282,290 |
| src-tauri/tests/revision_conflict.rs | test | CRUD | Research 283 |
| src-tauri/tests/secret_boundary.rs | test | request-response/file-I/O | Research 285,288 |
| src-tauri/tests/windows_vault.rs | test | request-response | Research 286 |
| src-tauri/tests/crypto_fail_closed.rs | test | transform | Research 287 |
| src-tauri/tests/common/mod.rs | utility | file-I/O | Research 277–290 |
| scripts/verify-native.ps1 | test | batch/event-driven | Research 284,286,290 |

Directory-level research proposals are represented by mod.rs without inventing internal APIs. HTML/component/migration/script names remain planner suggestions. These are new-file candidates and require no changes to existing source.

## Pattern Assignments

### Build and desktop bootstrap

No analog exists for manifests, lockfiles, toolchain, Vite/TypeScript, HTML entries, Rust entrypoints or build.rs. Use Research 93–122 and 197–203 to establish the implementation. Generate lockfiles with package managers. Acquire single-instance ownership before opening DB and drain writer/pool on actual exit.

### Ordinary editor and safe contracts

No analog exists for src/editor or shared DTOs. Use UI-SPEC and D-10 for layout/tokens/focus/state; fixed-version research for real Monaco. Ordinary DTOs carry safe body/SecretRef/revision only. Preserve failed drafts and update baseline only after confirmed success. Do not copy simulated prototype persistence or secrets.

### Trusted secret entry and IPC authorization

No analog exists. Separate local HTML/WebView entry, no Monaco/shared ordinary store, runtime caller validation, narrow commands and request handle bound to target/field/revision/epoch/expiry/one-time use. No secret or authorization in URL. Private Rust secret input is not the ordinary serializable DTO. A modal or label alone is insufficient.

### Domain, application, SQLite and migration

No analog exists. Research 180–195,203,219–221 supplies bounded JSON/errors and transaction design. SQL ownership belongs to one repository, domain rules to Rust. Prepare parse/hash/crypto outside short write transaction; recheck revision/epoch/bindings inside it, commit body/revision/parent/hash/audit/encrypted records together. Research snippets are not compiled project APIs.

### Vault and crypto

No analog exists. Research 205–217 defines Windows Credentials and AEAD. Keep unsafe ownership/freeing in a small adapter. Existing keysets with missing root fail closed; do not replace the root. Encode AAD unambiguously and authenticate before using plaintext. Native errors become typed/redacted errors.

### Test harness and native evidence

No tracked harness or fixture/import conventions exist. Create isolated file DBs, controlled crash children, random dedicated credential namespaces with cleanup, and canary checks. Count executed tests: zero selection is not passing coverage. Native script collects evidence without manufacturing GUI, cross-user or offline success.

## Shared Patterns

These are required design contracts, not extracted source patterns.

| Concern | Apply to | Planning rule |
|---|---|---|
| Authorization | Tauri config/permissions/IPC/trusted requests | Enumerate commands, separate grants, verify runtime caller plus request binding. |
| Errors | Domain/application/adapters/vault/UI | Typed redacted errors, drafts preserved, commit before success, no downgrade/partial commit. |
| Validation | Domain/save | Server JSON, explicit budgets, all-retained-history promotion checks. |
| Transactions | Repository/lifecycle | One writer, guarded short transaction/CAS, per-connection PRAGMA, drain/pool close. |
| Confidentiality | All existing outputs | Safe DTO/SecretRef, no ordinary plaintext/log/history/broadcast/URL, canary every output. |
| Evidence | Every verification task | Distinguish compilation, mocks, browser and true Windows/WebView2/vault/crash observations. |

No eligible source excerpts exist for imports, guards, errors, validation or tests. Do not substitute invented functions or cite planning prose as implemented source.

## No Analog Found

All 39 proposed files lack eligible implementation analogs. This is expected for the first production slice. Establish conventions through a real UI → IPC → application → file SQLite → read tracer. File classifications are not a horizontal dependency order. The initial non-secret tracer must reject secret-value entry until trusted secret persistence exists; its completion is not all SAFE requirements complete.

## Metadata

Search scope: ConfigCenter graph, complete tracked inventory, prototype tracking check, project skill-directory existence.
Inputs read: AGENTS.md, 01-CONTEXT.md, 01-RESEARCH.md.
Eligible source found/read: 0/0.
Stopping reason: evidence establishes a greenfield implementation; broader search would invent unrelated conventions.
Source changes: none.


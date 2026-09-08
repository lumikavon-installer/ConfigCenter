# Walking Skeleton — ConfigCenter

**Phase:** 1 — secure-save-reopen
**Generated:** 2026-09-08
**Status:** Planned architecture contract; nothing in this file asserts implemented or verified capability.

## Capability Proven End-to-End

Target to prove: user edits JSON in real offline Windows WebView2, saves through restricted IPC and one Rust application writer into a migrated file SQLite database, exits and reopens the identical object; subsequent slices add stale-write conflict and trusted secret persistence.

The ROADMAP source goal is: 用户可在真实 Windows 桌面离线编辑 JSON，安全保存含秘密引用的配置，退出重启后可靠读取且不会覆盖并发更新。
User-story wording in 01-01 is a faithful presentation of this goal, not a new interview decision.

## Architectural Decisions

| Decision | Choice | Rationale |
|---|---|---|
| Framework | Tauri 2.11.5 runtime, React 19.2.8, Monaco 0.56.0 | D-04; actual local Windows desktop |
| Data layer | SQLx 0.9.0, libsqlite3-sys =0.37.0 bundled SQLite 3.51.3 | D-02/D-08; verified runtime engine and one guarded writer |
| Auth | Owned runtime WebView identity + narrow merged capabilities; native OS user boundary | No cloud account or HTTP listener introduced |
| Deployment target | Local dev desktop and default-feature Windows executable, no signing/publication | D-11; install/signing belongs Phase 7 |
| Directory layout | src/editor, src/secret-entry; Rust domain/application/sqlite/secrets/vault/crypto modules | One Rust rule owner; UI/IPC adapters contain no SQL or crypto policy |
| Vault | windows 0.62.2 Credentials generic credential, same-user local persistence | D-06; explicit native backend, RAII ownership |
| Crypto | AES-256-GCM, random 32-byte root/DEK, 12-byte nonce/16-byte tag | No custom cipher, RNG or hashing implementation |
| Delivery discipline | One package-lock.json and Cargo.lock, Rust 1.94.0 MSVC, Node/npm 24.12.0/11.7.0 | Exact builds; registry age heuristics are not malware evidence |

## Frozen Phase-Local Contracts

These are agent discretion decisions under CONTEXT, not newly user-confirmed public contracts.

- Names: Unicode-whitespace trim, 1–128 Unicode scalar values, no control characters, case-sensitive and no normalization. SQLite UNIQUE(workspace_id,name) uses equivalent binary equality; different spaces may share names. Empty input is a typed validation error.
- JSON: preserve submitted UTF-8 bytes, whitespace and line endings; content hash is SHA-256 of those bytes. All legal root forms including null/scalars/arrays remain supported. Rust serde_json arbitrary_precision avoids lossy numeric coercion. Reject empty/whitespace, BOM, duplicate object keys, unpaired surrogates and invalid grammar. Limit 1,048,576 UTF-8 bytes and 64 nested containers. Errors are sanitized code/line/column, never source snippets.
- Every successful accepted create/update appends one immutable revision and same-transaction success audit. Updates carry expectedRevision; current body/ref equality does not remove this requirement. UI may suppress unchanged actions. Stale equal-content replay conflicts. Correlation IDs identify outcomes but do not silently convert accepted saves to no-ops. Initial 0001 audit schema persistently associates dataset/config/correlation with revision/parent/body hash using a unique success-receipt key; later plans query this association without rewriting an applied migration.
- Opaque IDs: cryptographic random identifiers for dataset/workspace/config/revision/request/keyset. Store dataset identity once. Config IDs remain stable across restarts; revisions have parent=null initially and previous current ID subsequently. UTC timestamps are metadata, never ordering/CAS authority.
- SaveRequest contains workspaceId, configId (preallocated for new draft), name, format=json, body, expectedRevision (null for create) and correlationId. ConfigView contains IDs/name/format/safe body/current revision/hash/safe metadata. SafeError contains enumerated code, safe message, optional nonsecret revision/correlation and safe diagnostic coordinates; no body/value/native exception dump. Plan 01-02 extends the already restricted read_config with optional outcomeCorrelationId, returning ReadConfigResult {config: ConfigView-or-null, outcome?: SaveOutcomeView}. SaveOutcomeView exposes status/correlationId and committed revisionId/parentRevisionId/bodyHash only. Durable receipt proves committed; bounded 256-entry synchronized OperationRegistry proves exact live pending or confirmed terminal rejected; absent receipt or restarted/evicted registry means unknown. Never infer failed/noncommitted from absent history, unchanged body or process restart; wrong-target queries reveal no receipt. No extra permission or arbitrary audit query is added.
- Domain SecretRef is a versioned reserved JSON object: key "$configcenter.secretRef" containing version=1, opaque id, configId, fieldPath, keysetId and generation. Its sole property is reserved; main can preserve an existing exact core-minted reference but cannot forge, move, expand or resolve it. Rust supplies refs on accepted save. Ordinary revisions preserve refs; reference serialization never carries value, ciphertext or vault bytes.
- Declare fields with canonical RFC6901 pointers, including escaped Unicode keys and array elements. Empty pointer is not a field declaration (ordinary scalar root JSON still valid). Append resolves to canonical index against frozen draft. Reject ambiguous indexes, duplicate/ancestor-overlapping targets or ref movement. Declaration may insert a new absent object member or array element in the nonsecret draft using core-owned ref metadata; no value input exists in the ordinary UI.
- Before declaring on existing config, inspect all retained historical plain values and overlapping subtrees, including removed old fields. Historical plaintext promotion is denied; don't claim new config/reference/undo clearing deletes old exposure. Complete restore/history UI belongs Phase 2; schema must preserve current generation binding and lock epoch for that extension.
- Secret values: nonempty, <=65,536 UTF-8 bytes, whitespace meaningful and not trimmed. At most 64 declared fields; all supplied before any business commit. Prepared buffers <=8 MiB global; request TTL five minutes monotonic; one-use handle bound to caller/window/dataset/workspace/config/path/base revision/generation/epoch. Writer queue <=64; admission deadline ten seconds; SQLite busy timeout five seconds. When accepted into transaction, an unknown response is not a confirmed rollback.
- AAD: UTF-8 serialization of ordered typed array [purpose, app_id, schema_version, dataset_id, workspace_id, config_id, canonical_field_path, keyset_id, generation]. For DEK wrapping purpose=workspace-dek-wrap and config/path/generation slots null; for fields purpose=secret-field. Encode strings through serde_json, never delimiter concatenation. Algorithm aes-256-gcm and schema_version=1.
- Nonces are unique per actual encryption key and purpose, not per arbitrary ciphertext record. Wrapping uses stable root identity/version across all keysets/workspaces using that root; field encryption uses stable DEK identity/keyset across its configs/fields/generations. Distinct keyset IDs in this phase mean independently generated DEKs; any future rewrap of unchanged DEK must retain its DEK nonce domain. Before encryption, the same desktop writer durably reserves a random nonce in crypto_nonce_reservations with UNIQUE(key_domain,purpose,nonce); consume a private ReservedNonce only once. At most three fresh RNG candidates/reprepare attempts; collision exhausts safely. Reservations carry only key identity/purpose/nonce and survive cancellation/crash forever in this phase. They never contain plaintext, ciphertext, shells or business revision/audit state. Envelopes reference the correct reservation and domain; concurrent prepare collisions reject before encryption, commit-domain conflicts roll back and require full re-encryption with a new reserved nonce outside the business transaction, never nonce mutation on existing ciphertext. Unused reservations are excluded only from business old/new tuple equality, not database integrity/foreign-key/domain checks.
- Root credential target: app ID + dataset ID + root version; CRED_TYPE_GENERIC with CRED_PERSIST_LOCAL_MACHINE means local persistence under current user credentials. Exclusive dataset ownership precedes DB/requests. RootProvisioner single-flights each dataset/root-version target across all workspaces and holds its guard over native read, optional creation and readback. First read and reuse any valid existing root, including an orphan while no keysets exist. Only explicit native NOT_FOUND plus no referencing keysets permits generation/write; malformed existing target fails closed, never overwrite or repair it. Compare generated key to readback before releasing guard; mismatch fails without rewrite. Existing keysets + unavailable root never trigger regeneration. Root remains only in native vault; DB has wrapped DEK/envelope. Interleaved first-secret requests cannot replace a winning root, and all committed keysets must authenticate after restart. Failed initial save may retain a valid reusable orphan root.
- Migrations run through SQLx on actual file DB before exposing commands; current service validates required schema and per-connection settings. Active DB must be local per-user disk, not UNC/network/share/cloud-sync directory. One owner acquires single-instance before DB. Connection settings WAL, synchronous FULL, foreign_keys ON, busy_timeout=5000, actual SQLite 3.51.3/source/compile options are read back.
- First slice command inventory: list_workspaces, list_configs, read_config, create_config, update_config, exit_app. Secret slice registers begin_secret_save and explicitly adds allow-begin-secret-save to capabilities/main.json with nonsecret metadata DTO only; claim_secret_request, submit_secret_save, cancel_secret_save remain owned trusted-entry-only. Native tracer must prove main can begin the request yet cannot claim/submit/cancel values. New commands require explicit inventory/grant tests. No REST/MCP/secret-read listener or generic filesystem/shell/SQL/window-eval interface.
- Main route index.html and trusted route secret-entry.html are fixed local entries. Frontend imports bundled editor.worker and json.worker using Vite ?worker. Only native-test feature adds Rust-owned test orchestration; default-feature builds/bundles must exclude test commands, eval grants, arbitrary dataset overrides and fixture binaries.
- Runtime evidence artifacts under artifacts/phase-01 are generated by execution; never committed with invented passed outcomes. A test dataset override exists only in native-test; default-build acceptance uses the app's dedicated development dataset established before tests, not a general untrusted path argument.

## Reversibility and Budget

Schema/envelope are versioned internal contracts with costly changes, currently confined to new development datasets. No production data rewrite, root deletion, public format freeze, signing or release is planned. Before any later action that migrates real existing user data or publishes those contracts, the executor must return a concrete decision checkpoint naming target dataset/format and migration impact. Existing locked choices D-01..11 are not re-asked.

Four plans, waves 1→2→3→4. The first tracer has greenfield manifests/build/capability/module wiring in the same task because splitting those into standalone foundation tasks would violate the required first real UI→file DB slice. The secret tracer similarly includes its independent HTML/capability/vault wiring. These are explicit task-file-count exceptions for vertical bootstrap, not blank-check subsystem buildout. All other implementation tasks list at most five files; maximum three tasks per plan. Raw/calibrated estimates 65k/45k/70k/40k tokens at factor 1 (zero samples, low confidence), under 100k half-window each. Discovery is satisfied by current phase research; no production analog/history/graph exists.

## Stack Touched in Phase 1

- [ ] Project scaffold, exact toolchain/build/test scripts
- [ ] Main and isolated trusted local routes
- [ ] Real migrated file database read and write
- [ ] Interactive UI wired to actual restricted IPC
- [ ] Local full-stack dev run and default Windows executable observed

## Out of Scope (Deferred to Later Slices)

Five-format completion, search/tags/favourites/recycle/history diff/Schema/complete session lock and generation replacement; import/export/backup/rotation; full tray/autostart; REST; MCP/Skill; signing/install upgrade and full performance acceptance. These remain roadmap-owned and are not represented by enabled fake controls.

## Subsequent Slice Plan

- Phase 2: daily configuration library/edit/history and secret sessions.
- Phase 3: recoverable import, backup and key migration.
- Phase 4: Windows resident lifecycle and truthful health state.
- Phase 5: controlled local REST adapter over same application.
- Phase 6: MCP stdio/Skill over desktop owner.
- Phase 7: signed Windows install, complete outputs and measured performance.

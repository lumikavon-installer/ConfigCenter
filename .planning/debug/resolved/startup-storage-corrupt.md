---
status: resolved
trigger: "修改启动错误"
created: 2026-09-10
updated: 2026-09-10
---

# Startup STORAGE_CORRUPT

## Symptoms
- Expected: release executable opens the desktop window.
- Actual: setup returns STORAGE_CORRUPT and Tauri panics before opening a window.
- Reproduction: npm run tauri -- build --no-bundle; launch src-tauri/target/release/configcenter.exe.
- Timeline: reproduced in this session; earlier working state unknown.

## Current Focus
- hypothesis: Git's Windows CRLF conversion changed SQLx migration checksums.
- next_action: complete; release application is running against the original database.

## Evidence
- Release build succeeded; startup failed twice with STORAGE_CORRUPT.
- sqlite.rs maps all migration errors to STORAGE_CORRUPT, masking the actual failure category.
- GSD init.debug completed; specialized agents are not installed in the active runtime. Main agent owns diagnosis, edits and final verification under repository instructions.

## Resolution
- root_cause: all three working migration files use CRLF, while every stored SHA-384 matches exactly the LF form. Database quick_check is ok and foreign_key_check reports zero violations.
- fix: repository attributes enforce LF for SQL migrations; build script watches migrations so SQLx embedded bytes refresh. No database metadata or configuration is rewritten.
- verification: `npm run tauri -- build --no-bundle` passed. All three SHA-384 migration checksums match the original database. `git -c core.autocrlf=true cat-file --filters` preserves exact LF bytes for every migration. Native release process 36476 opened a responding ConfigCenter window (handle 9508012). Logical database SHA-256 before/after startup is identical; quick_check remains ok. `git diff --check` passed.
- files_changed: `.gitattributes`, `src-tauri/build.rs`; migration working files normalized to their existing Git LF content with no SQL changes.
- scope: startup regression fixed; this does not replace full product acceptance or installer testing. Existing Cargo.toml working-tree status was present before this fix and has no content diff.

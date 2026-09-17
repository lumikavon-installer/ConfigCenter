---
quick_id: 260915-iez
slug: zip-import-export
status: planned
created: 2026-09-15
---

# Zip 导入导出（桌面设置 + 本机 HTTP API）

用户请求：设置中实现导入导出功能（zip），并支持通过 API 导入导出。
交互确认的决策：

1. 两段式导入：选择 zip → 预检（不写库）→ 预览冲突 → 确认后原子提交（对齐 PORT-01/04、REST-05）。
2. 同名配置覆盖为新的修订；空间按名称复用，不存在则新建。
3. 桌面文件选择使用原生对话框（新增 `tauri-plugin-dialog`；对话框由 Rust 侧打开，路径不经过 IPC）。
4. 导出全部空间；JSON 中的 `$configcenter.secretRef` 脱敏为 `{"$configcenter":"redacted"}`（与 REST 投影一致）；
   导出不含秘密明文/密文/vault 数据；导入含引用正文被拒绝。

## Scope

- 新增 `src-tauri/src/archive.rs`：zip 编解码（`zip =8.6.0`，仅 `deflate-flate2`）、manifest v1、
  路径/大小/条目/压缩比限制、正文 hash 校验；纯编解码，无数据库访问。
- `domain.rs`：从 `rest.rs` 迁移 `redact_secret_references`；新增 `ARCHIVE_*`/`EXPORT_FAILED` 错误文案；导入导出 DTO。
- `sqlite.rs`：`import_batch`（单事务：新建空间 + 逐项 claim/revision/audit；更新项校验 expected revision 与
  `SECRET_BOUNDARY` 前值）；`utc_timestamp`。
- `application.rs`：`export_archive` / `preview_import` / `commit_import`；新增 `WriteCommand::Import`。
- `lib.rs`：`export_configs` / `preview_import` / `commit_import` 命令（Rust 侧原生对话框，`preview` 只返回句柄，
  路径保存在 `CoreState`，5 分钟 TTL）；命令清单 `build.rs`、`capabilities/main.json`、`ALL_COMMANDS`。
- `rest.rs`：`GET /api/v1/export`（zip 字节，read scope）；`POST /api/v1/import/preview`、
  `POST /api/v1/import/commit`（write scope，body 即 zip，32 MiB 上限，可选 `If-Match: "<sha256>"`）。
- 前端 `contracts.ts` + `main.tsx` 设置弹窗：导出、预检预览、确认导入、结果/错误提示；`tokens.css` 少量样式。
- 测试与清册：`security_inventory.rs`（23→26）、`verify-native.ps1`（25/15 → 28/18）；archive/service/REST 单测。

## Non-goals

- 不实现 Phase 3 的 skip/rename/merge 逐项选择、字段 diff、便携加密包、SQLite 本机备份恢复（PORT-03/06/07/08）。
- 不导入 secretRef（导入即拒绝）；不导出任何 vault/keyset/密文数据。
- REST 不接受任意文件路径（body 即文件内容，符合 REST-05）。

## Tasks

1. [ ] 依赖：`zip =8.6.0`（`default-features=false, features=["deflate-flate2"]`）、`tauri-plugin-dialog =2.7.3`，刷新 lock。
2. [ ] `archive.rs` + 单测（round trip、路径逃逸、重复条目、hash 不一致、超限、引用拒绝）。
3. [ ] `domain.rs`/`sqlite.rs`/`application.rs` 领域与事务实现 + 集成测试（导出→导入新库→再次导入覆盖）。
4. [ ] `lib.rs` 命令 + 对话框 + `CoreState` pending preview；`rest.rs` 三端点 + 测试。
5. [ ] 清册/脚本更新。
6. [ ] 前端设置弹窗 UI 与契约。
7. [ ] 验证：`npm run build`、`cargo test --locked --lib --tests`、前端 node --test、`cargo check --features native-test --locked`。

## Verify

- `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib --tests` 全绿（新增 archive/import/REST 用例）。
- `cargo check --manifest-path src-tauri/Cargo.toml --locked --features native-test --lib` 通过（命令矩阵一致）。
- `npm run build`（tsc --noEmit + vite）通过；`node --test src/editor/save-state.test.mjs src/editor/validation-state.test.mjs`。
- 静态核对：导出 zip 中无 `$configcenter.secretRef` 原引用（脱敏），导入拒绝含引用正文；导入提交为单事务（任一失败回滚）。
- Windows 原生对话框与真实 GUI 验收不在本快速任务内声明（沿用既有 native 验收门槛）。

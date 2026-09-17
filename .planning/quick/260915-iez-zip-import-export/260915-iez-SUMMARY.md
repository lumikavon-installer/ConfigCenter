---
quick_id: 260915-iez
slug: zip-import-export
date: 2026-09-15
status: complete
commit: pending
---

# Summary 260915-iez: Zip 导入导出（桌面设置 + 本机 HTTP API）

## Done

- 新模块 `src-tauri/src/archive.rs`：zip 编解码（`zip =8.6.0`，`deflate-flate2` + 显式 `flate2/rust_backend`）、
  manifest v1（application/formatVersion/exportedAt/spaces/configs[file,bodyHash,redacted]）、
  条目名与路径逃逸校验、32 MiB 压缩包 / 1 MiB 单条 / 64 MiB 解压总量 / 条目数与压缩比上限、
  sha256 正文校验；秘密引用在解析时以 `ARCHIVE_REFERENCE` 拒绝。
- `domain.rs`：`content_hash_bytes`、`redact_secret_references`（自 `rest.rs` 迁移，REST 与导出共用）、
  导入导出 DTO（`ExportSummaryView`/`ImportPreviewView`/`ImportResultView`/`ImportSpaceView`/`ImportConfigs` 等）与
  `ARCHIVE_*`/`EXPORT_FAILED` 中文错误文案。
- `sqlite.rs`：`import_batch`（单 `BEGIN IMMEDIATE` 事务内建空间并逐项 claim/新修订/审计；更新项校验
  expected revision 与现有正文秘密引用，任一失败整体回滚）；`utc_timestamp`。
- `application.rs`：`export_archive`（全部空间；JSON 含引用时脱敏为 `{"$configcenter":"redacted"}`，无引用正文原样保留）、
  `preview_import`（只读预检，输出 create/replace/blocked 明细与 sha256）、
  `commit_import`（重新解析 + 重新计划 + 单事务写入；blocked 项报告但不写入）；新增 `WriteCommand::Import`。
- `lib.rs`：`export_configs` / `preview_import` / `commit_import` 命令；原生保存/打开对话框由 Rust 侧打开
  （`tauri-plugin-dialog =2.7.3`，路径不经过 IPC；`preview` 仅返回句柄，文件路径与 sha256 保存在 `CoreState`，
  5 分钟 TTL，提交前重新读文件并校验 sha256 与 `ARCHIVE_CHANGED`）；`CoreState.import_preview`。
- `rest.rs`：`GET /api/v1/export`（application/zip + attachment + no-store，read scope）；
  `POST /api/v1/import/preview`、`POST /api/v1/import/commit`（write scope，body 即 zip，路由级 32 MiB 上限，
  可选 `If-Match: "<sha256>"` 不符返回 412）；新增错误映射（ARCHIVE_*、WORKSPACE_NAME_CONFLICT 等）。
- 清册/脚本：`build.rs` 两个分支命令表、`capabilities/main.json`（allow-export-configs / allow-preview-import /
  allow-commit-import）、`lib.rs` 两个 handler 与 `ALL_COMMANDS`（25→28）、`security_inventory.rs` MAIN（23→26）、
  `verify-native.ps1` 隔离矩阵（25/15 → 28/18）、`scripts/native-isolation.js` 探测载荷补充 `previewId`。
- 前端：`contracts.ts` 新 DTO；`main.tsx` 设置弹窗「导入与导出」区（导出/导入按钮、结果与错误提示）、
  导入预览弹窗（空间/配置 create/replace/blocked 明细、失败留在弹窗内）、导入成功后刷新列表且不丢弃未保存草稿；
  API 示例弹窗新增 export/preview/commit 三段 curl 示例；`tokens.css` 新增 `.import-spaces` 样式。

## Verify

- `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib --tests`：全绿。
  新增：archive 3 例（round trip、引用拒绝/完整性/坏包、路径逃逸与坏 manifest）、
  `import_tests` 3 例（批量回滚、过期修订保留新正文、含引用配置 blocked 且导出脱敏）、
  `loopback_archive_endpoints_export_preview_and_commit_an_import`（导出→预检→提交→If-Match 412→401→
  3 MiB 正文走 32 MiB 路由上限）、`tests/archive_import_export.rs` 跨库 round trip 与两次导入覆盖。
- `cargo check/build --locked --features native-test --bin configcenter`：通过（命令矩阵与 capability 一致）。
- `npm run build`（tsc --noEmit + vite）：通过；`node --test` 前端 7 例通过。
- 安全性质：导出 zip 不含 `secretRef`/keyset/密文（测试断言）；导入含引用正文返回 `ARCHIVE_REFERENCE`；
  REST 不接受任意文件路径；桌面路径仅来自原生对话框且不出现在 IPC 入参；提交为单事务，任一失败回滚。
- 未声明：Windows 原生对话框真实交互、打包安装与真实 GUI 验收（沿用既有 native/Phase 7 门槛，尚未实测）。

## Notes

- 工作区在本次任务前已包含 260914-7pm（移除应用锁口令）的未提交改动；本任务沿用同一工作区，未提交、未改写 STATE 历史行。
- REST 设计与实现差异（设计稿 `/exports` 任务式端点）以代码为准，文档未改。

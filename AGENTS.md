# Repository Instructions

## Code Discovery

Prefer codebase-memory-mcp search_graph, trace_path, get_code_snippet, query_graph, then get_architecture for code discovery. Fall back to text/path search for non-code documents, string literals, configuration, or insufficient graph results. No production source code is established yet; docs/prototype is a demonstration only.

## Local File Inspection and Edits

Prefer FastCtx read/grep/glob with absolute paths. Batch text reads and follow exact Partial continuation parameters. Use FastCtx replace for mechanical replacements; use apply_patch for generated content and semantic edits. Preserve existing docs, PROMPT.md and unrelated untracked work.

<!-- GSD:project-start source:PROJECT.md -->

## Project

**ConfigCenter**

面向个人开发者、运维与高级用户的本地优先配置管理桌面应用。通过 Tauri v2、Monaco Editor 与 SQLite 统一管理 JSON、YAML、TOML、dotenv 和纯文本配置，让用户在桌面完成编辑、版本追踪、秘密管理和备份，并让本地工具通过受控 REST/MCP 复用同一能力。

**Core Value:** 用户能够可靠地保存、找回和复用配置，同时秘密明文不会进入普通配置历史或自动化接口。

### Constraints

- **确认的技术**：Tauri v2、SQLite3、Monaco；Rust 核心承载唯一领域规则，IPC/REST/MCP 仅为适配器。
- **安全**：秘密首次持久化前声明；历史明文提升默认拒绝。根密钥只在 OS 安全存储；普通 DTO/历史只保留引用；agent 路径无秘密值或秘密 URL。vault 不可用时失败关闭。
- **可靠性**：SQLite WAL/FULL/foreign_keys/busy_timeout 回读，单写入器，短事务；导入唯一提交点为 SQLite；恢复前排空并关闭连接池，校验业务与密码学可恢复性。
- **权限**：REST 默认关闭、仅 IP 字面量回环；token/scope/Host/Origin/限流/版本验证；MCP stdio 经用户 ACL grant 连接桌面核心，不新增数据库写入者。
- **交付**：锁定发布依赖和协议日期；真实 Windows 安装包与 WebView2 测试为交付门槛，静态或浏览器验证不可替代。
- **性能目标**：4C/8GB/NVMe Windows 11，冷启动 P95 <=2.5s；10k 配置/100k 修订搜索 P95 <=150ms，30 次；1 MiB 编辑输入 P95 <=50ms/滚动 >=45fps，60 秒。均尚未实测。
- **假设**：Windows 10/11、单设备单用户、应用 ID xyz.131494.configcenter、P0 五种格式、本机脚本客户端作为可修改规划假设；签名发布/公开格式冻结前关闭相关决策。
- **时间与预算**：未提供日期、成本或商业收入目标，不虚构承诺。

<!-- GSD:project-end -->

<!-- GSD:stack-start source:research/STACK.md -->

## Technology Stack

## 推荐技术栈

### 核心技术

| 技术 | 核验版本 | 用途及推荐理由 | 证据/状态 |
|---|---|---|---|
| Tauri Rust runtime | 2.11.5，2026-07-01 | 符合已确认桌面壳选型；Rust 侧管理托盘、单实例、窗口和 capability | 官方发布目录与 GitHub Release 一致；MEDIUM [S1][S2] |
| Tauri JS API / CLI / tauri-build | 2.11.1 / 2.11.4 / 2.6.3 | 分别固定，不把所有 Tauri 包强行设成 runtime 的补丁号 | 各组件独立发布；MEDIUM [S1] |
| Monaco Editor | 0.56.0，2026-07-20 | 本地 ESM 编辑、diff、JSON worker；避免 CDN 带来的离线失败 | 固定 release 与 ESM 文档；MEDIUM [S3][S4] |
| React / React DOM | 19.2.8 / 19.2.8 | UI 组件；两者保持同版 | 注册表读取到已发布版本；组合验收待做；MEDIUM [S14] |
| TypeScript / Vite | 7.0.2 / 8.2.2 | 类型检查及本地静态资源构建 | 注册表已核验；Vite 的 Node engines 为 `^20.19.0 || >=22.12.0`；MEDIUM [S14] |
| Rust 工具链 | 不低于 1.94.0；具体稳定补丁首阶段固定 | SQLx 0.9.0 的 MSRV 为 1.94.0，不能沿用只满足旧 Tauri 示例的编译器 | 固定 SQLx Cargo.toml；MEDIUM [S5] |
| SQLx | 0.9.0，release tag 日期 2026-05-21 | 与 Tokio 共享异步生态，迁移和事务都在 Rust 侧 | release 与 docs.rs 交叉验证；MEDIUM [S5][S6] |
| libsqlite3-sys + bundled SQLite | **0.37.0 + 3.51.3** | 当前已核验、满足 SQLx 范围并含 WAL-reset 修复的明确组合 | 固定 rusqlite v0.39.0 manifest 和 sqlite3.h；MEDIUM [S7][S8] |
| rmcp / rmcp-macros | 3.2.0 / 3.2.0，2026-08-31 | 官方 Rust SDK，支持要求的 MCP 2026-07-28；P0 只启用 stdio 所需能力 | release、固定 README、model.rs 三方核验；MEDIUM [S10][S11] |

### 支持库

| 库 | 已发布候选 | 用途与引入时机 |
|---|---|---|
| Tokio | 1.53.1 | 用例、SQLx pool 与 Axum 的运行时；通过 Tauri 管理的运行时整合，避免每个 adapter 自建 runtime |
| Axum / Tower | 0.8.9 / 0.5.3 | REST 阶段的路由、限流、鉴权；默认关闭 listener |
| Serde / schemars | 1.0.229 / 1.2.2 | DTO 与 schema；rmcp 3.2.0 固定 manifest 使用 schemars 1.x，避免旧 0.8 类型混用 [S12] |
| jsonschema | 0.55.0 | 服务端 JSON Schema 校验；只允许本地受控 schema，外部引用解析、资源上限和 features 待该阶段核验 |
| aes-gcm / argon2 / zeroize | 0.11.1 / 0.6.0 / 1.9.0 | 分别用于既定 AEAD、便携口令派生和尽力清零；参数、随机源、AAD、nonce、内存上限需安全方案与测试闭合 |
| tracing | 0.1.44 | 白名单结构化审计与诊断；不得记录配置正文、秘密、token 或口令 |
| Zustand / TanStack Query | 5.0.15 / 5.102.8 | 可选；分别管理 UI 状态和脱敏读取缓存。首切片无需为简单状态引入两个系统 |
| OS vault adapter | **具体 crate/后端待首阶段固定** | 根密钥必须落 Windows 原生安全存储，vault 不可用时失败关闭 |

### 开发与交付工具

| 工具/产物 | 用途 | 实施要求 |
|---|---|---|
| Cargo.lock、前端 lockfile、rust-toolchain.toml | 可复现构建 | 一种前端包管理器；记录完整版本和 registry checksum |
| Windows MSVC 工具链与 WebView2 | 原生构建、真实编辑和窗口行为 | 按 Tauri prerequisites 设置；记录安装包实际 WebView2 版本 [S16] |
| Cargo test / 数据库集成测试 | 并发、事务、恢复、canary secret | 文件数据库测试，不把内存 SQLite 当 WAL 证明 |
| 浏览器组件测试 + Windows 桌面自动化 | 交互与原生行为分开验证 | 浏览器不能证明托盘、自启、ACL、vault 或安装包可用 |

## SQLite 兼容性与 WAL 修复门槛

| 组合/声明 | 本次结论 | 实施动作 |
|---|---|---|
| SQLx 0.9.0 + libsqlite3-sys 0.37.0 | 固定 manifest 的允许范围为 `>=0.30.1, <0.38.0`；0.37.0 的 bundled header 为 SQLite 3.51.3 | 显式精确固定 0.37.0，生成 lockfile 后核验 Cargo dependency tree 和最终二进制 |
| SQLx 0.9.0 + 最新 libsqlite3-sys 0.38.2 | 0.38.2 已发布，但超出 SQLx 上限 | 不强制覆盖依赖范围；不引入第二个带 `links=sqlite3` 的绑定来拼凑版本 |
| SQLx 0.8.6 + 新 sys 0.37.0 | 旧固定 manifest 要求 sys 0.30.1 的兼容范围，不接受 0.37.0 | 不复制旧教程组合；如保留旧 SQLx，需单独证明受控 unbundled/backport 链路 [S13] |
| SQLite 最新稳定候选 3.53.4 | 官方已发布（2026-07-24），但不等于上述 SQLx bundled 组合实际携带它 | 首阶段选择可核验的 3.51.3 修复组合；发布前再评估后续安全修复和受支持分支，不称它“当前最新 SQLite” |

## MCP 版本与适配器门槛

## 安装示例

# MCP 阶段再引入；不要为 P0 启用 HTTP 服务 features。

## 替代方案与不采用项

| 推荐 | 替代 | 何时再考虑/当前不采用原因 |
|---|---|---|
| Tauri v2 | Electron | 若目标 WebView2 环境无法满足编辑器验收，再提出选型变更；当前 Tauri 是确认约束 |
| SQLx 单一 repository | rusqlite 专用 DB 线程 | 如果必须使用 SQLx 范围外的新 bundled 引擎且升级路线不可行，可单独评估；不让两个数据库栈各自管理事务 |
| 本地 Monaco ESM | CDN/AMD loader | 不采用在线资源作为运行依赖；固定版本的 Vite `getWorker` 集成须在生产包离线验证 [S4] |
| 明确的 Rust 应用命令 | 前端 SQL/fs/shell 通用插件 | 通用数据库和文件接口会绕过秘密、版本和审计不变量，不向 WebView 暴露 |
| SQLite 本地磁盘 | 网络共享、云同步目录里的活跃 DB | WAL 共享内存假设不适合跨机器文件系统；使用显式导出/备份 [S9] |
| 原生根密钥 + 每空间 DEK | 固定密钥、明文设置、数据库旁密钥文件 | 不满足已确认秘密边界；也不能把全库加密当作秘密 DTO、历史脱敏的替代 |

## 阶段门槛与未知项

## 来源

- [S1 Tauri 官方生态发布目录](https://tauri.app/release/)：各组件独立版本与日期。
- [S2 Tauri releases](https://github.com/tauri-apps/tauri/releases)：runtime 2.11.5。
- [S3 Monaco v0.56.0](https://github.com/microsoft/monaco-editor/releases/tag/v0.56.0)：稳定版发布日期。
- [S4 固定 Monaco ESM 文档](https://github.com/microsoft/monaco-editor/blob/v0.56.0/docs/integrate-esm.md)：Vite worker 接口。
- [S5 SQLx v0.9.0 Cargo.toml](https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/Cargo.toml)、[SQLite driver manifest](https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/sqlx-sqlite/Cargo.toml)：MSRV、features、sys 范围。
- [S6 SQLx v0.9.0 release](https://github.com/transact-rs/sqlx/releases/tag/v0.9.0)、[发布 API 文档](https://docs.rs/sqlx/0.9.0/sqlx/)：版本与 runtime 支持。
- [S7 libsqlite3-sys 0.37.0 发布信息](https://docs.rs/crate/libsqlite3-sys/0.37.0)、[固定 manifest](https://raw.githubusercontent.com/rusqlite/rusqlite/v0.39.0/libsqlite3-sys/Cargo.toml)：版本和发布日期。
- [S8 固定 bundled sqlite3.h](https://raw.githubusercontent.com/rusqlite/rusqlite/v0.39.0/libsqlite3-sys/sqlite3/sqlite3.h)：3.51.3 和 source ID。
- [S9 SQLite WAL 官方文档](https://sqlite.org/wal.html)、[3.53.4 发布说明](https://www.sqlite.org/releaselog/3_53_4.html)：WAL 修复分支与当前发布。
- [S10 rmcp 3.2.0 发布](https://github.com/modelcontextprotocol/rust-sdk/releases/tag/rmcp-v3.2.0)、[固定 README](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.2.0/README.md)：已发布 SDK 协议支持。
- [S11 固定 model.rs](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.2.0/crates/rmcp/src/model.rs)、[2026-07-28 规范](https://modelcontextprotocol.io/specification/2026-07-28)：日期语义交叉核验。
- [S12 固定 rmcp crate manifest](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.2.0/crates/rmcp/Cargo.toml)：schemars、Tokio、transport features；[workspace manifest](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.2.0/Cargo.toml)：Rust 1.88，低于 SQLx 的整体下限。
- [S13 SQLx 0.8.6 SQLite manifest](https://raw.githubusercontent.com/transact-rs/sqlx/v0.8.6/sqlx-sqlite/Cargo.toml)：旧 sys 依赖约束。
- S14 官方注册表实时响应：[React](https://registry.npmjs.org/react/latest)、[React DOM](https://registry.npmjs.org/react-dom/latest)、[TypeScript](https://registry.npmjs.org/typescript/latest)、[Vite](https://registry.npmjs.org/vite/latest)、[Zustand](https://registry.npmjs.org/zustand/latest)、[Query](https://registry.npmjs.org/@tanstack/react-query/latest)；Rust 支持库通过 `https://crates.io/api/v1/crates/{name}` 的 `max_stable_version` 核验。动态端点不构成未来版本承诺。
- [S15 keyring 4.2.0 官方 API 文档](https://docs.rs/keyring/4.2.0/keyring/)：需要选定凭据存储的应用应使用 core 与明确后端。
- [S16 Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/)、[capabilities](https://v2.tauri.app/security/capabilities/)：构建环境及权限边界。

<!-- GSD:stack-end -->

<!-- GSD:conventions-start source:CONVENTIONS.md -->

## Conventions

Conventions not yet established. Will populate as patterns emerge during development.
<!-- GSD:conventions-end -->

<!-- GSD:architecture-start source:ARCHITECTURE.md -->

## Architecture

Architecture not yet mapped. Follow existing patterns found in the codebase.
<!-- GSD:architecture-end -->

<!-- GSD:skills-start source:skills/ -->

## Project Skills

No project skills found. Add skills to any of: `.claude/skills/`, `.agents/skills/`, `.cursor/skills/`, `.github/skills/`, or `.codex/skills/` with a `SKILL.md` index file.
<!-- GSD:skills-end -->

<!-- GSD:workflow-start source:GSD defaults -->

## GSD Workflow Enforcement

Before using Edit, Write, or other file-changing tools, start work through a GSD command so planning artifacts and execution context stay in sync.

Use these entry points:

- `$gsd-quick` for small fixes, doc updates, and ad-hoc tasks
- `$gsd-debug` for investigation and bug fixing
- `$gsd-execute-phase` for planned phase work

Do not make direct repo edits outside a GSD workflow unless the user explicitly asks to bypass it.
<!-- GSD:workflow-end -->

<!-- GSD:profile-start -->

## Developer Profile

> Profile not yet configured. Run `$gsd-profile-user` to generate your developer profile.
> This section is managed by `generate-claude-profile` -- do not edit manually.
<!-- GSD:profile-end -->

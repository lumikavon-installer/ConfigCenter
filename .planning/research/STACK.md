# ConfigCenter 技术栈研究

**领域：** Windows 优先、本地离线配置管理桌面应用  
**研究日期：** 2026-09-07（America/New_York；部分请求 UTC 已为 09-08）  
**置信度：** MEDIUM。GSD `classify-confidence --provider websearch --verified` 返回 MEDIUM；下列版本事实使用官方发布页、固定 tag 源码或官方包注册表交叉核验。整体组合尚未编译或在 Windows 安装包中验收。

## 推荐技术栈

保留 Tauri v2、React/TypeScript/Vite、Monaco ESM、Rust 领域核心与 SQLite/SQLx。首阶段锁定下表的已发布候选，并验证实际依赖解析。MCP `2026-07-28` 已找到发布 SDK 支持证据，无需因协议不存在而改写需求；仍需目标客户端和桌面进程桥接验收。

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

版本表是首阶段待验收的锁定候选，不表示整套依赖已经解析、构建成功。特别是 TypeScript 7 与 Vite 8，应使用对应官方发布的 React 插件并核对 peerDependencies；本研究没有编造插件补丁版本。构建机固定满足 Vite engines 的受支持 Node 版本；Node 不随桌面应用作为服务器发布。

### 支持库

下列版本由 crates.io/npm 注册表于研究日期实时读取，仅证明已发布。不要一次性安装所有可选库；在对应阶段引入并确认 features/MSRV/API。推荐用途来自现有架构约束。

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

**OS vault 的新兼容性发现：** 当前 `keyring` 4.2.0 已发布，但官方文档明确区分简单 v1/CLI 模式与需要控制具体凭据存储的应用。ConfigCenter 应评估 `keyring-core` 加明确 Windows store，或封装直接 Windows 原生接口；不能将旧 `keyring` 示例的 feature 名直接迁移到 4.x，更不能以 mock/文件回退宣称 OS vault 完成。本研究不虚构相关 store crate 的版本。[S15]（MEDIUM）

### 开发与交付工具

| 工具/产物 | 用途 | 实施要求 |
|---|---|---|
| Cargo.lock、前端 lockfile、rust-toolchain.toml | 可复现构建 | 一种前端包管理器；记录完整版本和 registry checksum |
| Windows MSVC 工具链与 WebView2 | 原生构建、真实编辑和窗口行为 | 按 Tauri prerequisites 设置；记录安装包实际 WebView2 版本 [S16] |
| Cargo test / 数据库集成测试 | 并发、事务、恢复、canary secret | 文件数据库测试，不把内存 SQLite 当 WAL 证明 |
| 浏览器组件测试 + Windows 桌面自动化 | 交互与原生行为分开验证 | 浏览器不能证明托盘、自启、ACL、vault 或安装包可用 |

## SQLite 兼容性与 WAL 修复门槛

SQLite 官方 WAL 文档指出，WAL-reset 问题影响到 3.51.2；3.51.3 起修复，并提供 3.44.6、3.50.7 回补。多连接同时写入或 checkpoint 是风险条件，应用的单写入队列不能替代引擎修复。[S9]（MEDIUM）

| 组合/声明 | 本次结论 | 实施动作 |
|---|---|---|
| SQLx 0.9.0 + libsqlite3-sys 0.37.0 | 固定 manifest 的允许范围为 `>=0.30.1, <0.38.0`；0.37.0 的 bundled header 为 SQLite 3.51.3 | 显式精确固定 0.37.0，生成 lockfile 后核验 Cargo dependency tree 和最终二进制 |
| SQLx 0.9.0 + 最新 libsqlite3-sys 0.38.2 | 0.38.2 已发布，但超出 SQLx 上限 | 不强制覆盖依赖范围；不引入第二个带 `links=sqlite3` 的绑定来拼凑版本 |
| SQLx 0.8.6 + 新 sys 0.37.0 | 旧固定 manifest 要求 sys 0.30.1 的兼容范围，不接受 0.37.0 | 不复制旧教程组合；如保留旧 SQLx，需单独证明受控 unbundled/backport 链路 [S13] |
| SQLite 最新稳定候选 3.53.4 | 官方已发布（2026-07-24），但不等于上述 SQLx bundled 组合实际携带它 | 首阶段选择可核验的 3.51.3 修复组合；发布前再评估后续安全修复和受支持分支，不称它“当前最新 SQLite” |

首阶段必须从**应用实际打开的数据库连接**读取 `sqlite_version()`、`sqlite_source_id()`、编译选项和 WAL/FULL/foreign_keys/busy_timeout，保留证据。若解析出其他 sys 或引擎来源不符，则 SQLite 门槛失败。备份使用一致性快照；恢复测试须排空并关闭整个 pool 后替换文件。这里仅核验版本修复来源，尚未执行 WAL 竞争、掉电或恢复实验。

## MCP 版本与适配器门槛

rmcp 3.2.0 的固定发布 README 明确声明支持稳定 MCP `2026-07-28`，列出 discover/协商、MRTR 和新 HTTP headers；固定 `model.rs` 也包含该日期规范的字段语义。由此可关闭“是否存在已发布 SDK 支持该规范”的研究问题。[S10][S11]（MEDIUM）

仍须在 MCP 阶段建立 **SDK 3.2.0 × 2026-07-28 × 目标客户端实际版本** 矩阵，核验 discover/supportedVersions、每请求元数据、输入输出 schema、确认/超时、stdout 纯协议和 stdin 关闭。SDK 同时兼容旧版，不等于应用应自动接受旧版；现代版本白名单与显式 legacy adapter 必须按产品策略配置。

P0 stdio 子进程只桥接桌面核心，经当前用户 ACL 和 grant 调用同一应用服务；它不得打开独立写数据库连接。HTTP headers、POST/Accept 与无会话 HTTP 的专项验收属于 **P1 Streamable HTTP**；MRTR 是跨传输能力，P0 如用其实现确认也必须验收。不要将 docs/06 综合验收表机械转成 P0 HTTP 开发任务。确认记录需绑定操作摘要、目标版本与授权上下文，客户端不支持可靠确认时返回 `CONFIRMATION_REQUIRED`。以上为项目实施约束，SDK 支持事实不能替代这些测试。

## 安装示例

仅供实施阶段使用，本轮未运行安装、未生成工程。先关闭工具链、插件 peerDependency 和 SQLite 解析门槛，再执行：

```powershell
npm install --save-exact react@19.2.8 react-dom@19.2.8 monaco-editor@0.56.0 @tauri-apps/api@2.11.1
npm install --save-dev --save-exact typescript@7.0.2 vite@8.2.2 @tauri-apps/cli@2.11.4
```

Rust 最小方向（features 取自固定发布 manifest；仍需编译验证）：

```toml
[dependencies]
tauri = { version = "=2.11.5", features = ["tray-icon"] }
sqlx = { version = "=0.9.0", default-features = false, features = ["runtime-tokio", "sqlite-bundled", "migrate", "macros"] }
libsqlite3-sys = { version = "=0.37.0", default-features = false, features = ["bundled"] }

# MCP 阶段再引入；不要为 P0 启用 HTTP 服务 features。
rmcp = { version = "=3.2.0", default-features = false, features = ["server", "macros", "transport-io"] }
```

SQLx 0.9.0 的宽泛 `sqlite` feature 会额外包含扩展加载等能力；建议这里使用明确的 `sqlite-bundled`，按实际用例再增加所需能力。[S5]（MEDIUM）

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

1. **首个保存/重启读取切片之前：** 工具链/完整依赖可解析；SQLx 精确 sys 与运行时 SQLite 来源正确；Monaco workers 在真实 WebView2 和生产 CSP 下离线工作；Windows vault 后端已明确且不可用时失败关闭。
2. **秘密与备份之前：** 原生 vault/AEAD、KDF 上限、轮换崩溃恢复、完整快照与原子替换实测。注册表存在密码学库不等于方案已审查。
3. **MCP 之前：** 保留已验证 rmcp 3.2.0 支持结论，补完客户端矩阵、ACL/grant、可靠确认及协议 conformance。
4. **发布之前：** 再核验当前安全修复、锁文件、安装包和 WebView2 实际版本；测试 Win10/11 支持范围以及产品性能目标。研究未证明性能、签名、OS 集成或安装包交付。

## 来源

所有链接于上述研究日期访问。公开事实标 MEDIUM；选型建议是基于项目约束的推断，未测组合明确保留为 gate。没有将搜索摘要用作关键兼容结论的唯一证据。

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

研究执行说明：GSD research-plan 返回 websearch；已完成官方检索并将 MEDIUM 摘要存入 research-store。Context7 MCP 未暴露，ctx7 CLI 未找到；因此使用官方网页/固定发布源码。远程 Write 工具返回无已连接设备，按工作区 AGENTS.md 的生成内容规则使用 apply_patch 完成本地文件；未改动原始 docs、未执行安装或提交。

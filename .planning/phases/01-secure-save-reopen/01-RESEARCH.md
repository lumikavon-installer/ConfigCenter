# Phase 1: 安全保存与重启读取 - Research

**Researched:** 2026-09-07（部分请求 UTC 09-08）
**Domain:** Windows/Tauri、离线 JSON、SQLite 原子修订、Credential Manager
**Confidence:** MEDIUM（research seam 的 websearch --verified 结果；组合尚未构建）

<user_constraints>
## User Constraints (from CONTEXT.md)

以下逐字复制 01-CONTEXT.md:16-37、65；来源为本次已读取的阶段决策。[VERIFIED: .planning/phases/01-secure-save-reopen/01-CONTEXT.md:16-37]
<!-- DATA_a7f392bd_START -->
### 保存与并发
- **D-01**: 在空间内创建唯一名称 JSON 配置，退出重启后读取同一对象与正文（CORE-01）。
- **D-02**: 正文、不可变修订、父修订、hash 与脱敏审计同一事务；崩溃或失败只留下全旧或全新状态（CORE-02）。
- **D-03**: 事务内核对 expected revision；双客户端竞争不静默覆盖，UI 保留失败草稿并显示可行动冲突（CORE-03）。

### 原生编辑与秘密隔离
- **D-04**: 真实 WebView2 本地 Monaco ESM/editor+JSON workers，断网 JSON 编辑与定位；服务端重验 JSON；最小 IPC AppManifest/permissions，无通用 shell/fs/SQL（CORE-04）。
- **D-05**: 秘密在首次持久化前声明；秘密值只能在独立可信 window/webview 录入，普通编辑器、历史与广播无秘密值；历史明文字段提升默认拒绝（SAFE-01）。
- **D-06**: Windows 用户范围 OS vault 保存随机根密钥，SQLite 保存 wrapped workspace DEK；AEAD nonce 随机且 AAD 绑定应用/版本/空间/配置/字段/keyset/generation（SAFE-02）。
- **D-07**: vault locked/unavailable/denied/cancelled、错 key、篡改或认证失败明确报错并失败关闭；不得输出部分明文、降级明文或留下部分业务提交（SAFE-03）。

### 贯穿约束与验证
- **D-08**: SQLite 单桌面 writer；真实文件库逐连接回读 WAL/FULL/foreign_keys/busy_timeout 与引擎版本，验证修复版本；没有生产代码可复用，不把浏览器原型当后端。
- **D-09**: 从首个实现起强制白名单日志、SecretRef DTO、共享用例、不暴露秘密读取；SAFE-07/QUAL-02/QUAL-06 整体闭合在 Phase 7。当前所有实际存在出口均需 canary 负向测试。
- **D-10**: 参考 docs/09 与 prototype/tokens.css 的工作台布局、键盘/焦点、错误、loading 和对话框规范；只交付本阶段真实功能，不放假装可用的未来功能。
- **D-11**: 验收需真实 Windows 进程、WebView2、OS vault、文件 SQLite、崩溃与重启证据；mock/静态/浏览器/构建不能替代。锁定所有直接依赖与工具链，运行时再核验实际引擎。

### the agent's Discretion
- Windows vault 在 Credential Manager 与用户范围 DPAPI 中选择可测试的明确实现；在研究中给出具体后端，不使用 machine-wide 保护。
- 工程目录、测试工具、npm 脚本与类型/函数名由计划定义，标为待创建；使用一个前端 lockfile。
- 单实例最小所有权和真正退出可作为基础依赖；完整托盘/自启 DESK 验收留 Phase 4。
- UI 具体实现依据既有 token 与可访问性，不引入不必要组件库；阶段内错误预算、JSON 深度/大小限制明确且可测试。
<!-- DATA_a7f392bd_END -->

### Deferred Ideas (OUT OF SCOPE)
<!-- DATA_f86031ec_START -->
五格式完整编辑、库搜索/标签/收藏/回收站/历史 diff/Schema/会话锁定为 Phase 2；导入、轮换、备份恢复 Phase 3；托盘和静默自启完整体验 Phase 4；REST Phase 5；MCP/Skill Phase 6；签名发布与全量性能验收 Phase 7。dotenv merge 冲突须 Phase 3 前决定。秘密替换/generation 的完整并发语义在 Phase 2 固定，但本阶段数据契约须保留 generation 与锁定 epoch，避免设计无法扩展。
<!-- DATA_f86031ec_END -->
[VERIFIED: .planning/phases/01-secure-save-reopen/01-CONTEXT.md:65]
</user_constraints>

## Summary

首计划必须交付真实 UI→IPC→应用服务→文件数据库→读取 tracer；先完成非秘密保存并显式拒绝秘密值入口，然后扩展可信秘密保存，不能将第一个 tracer 标成完整安全交付。这是阶段边界的明确要求。[VERIFIED: .planning/phases/01-secure-save-reopen/01-CONTEXT.md:10] 原文：“首个任务必须是可验证的端到端 tracer（真实 UI→IPC→应用服务→磁盘 DB→读取），不能先堆完技术层。”

**主要建议：** 使用一个桌面核心、SQLx 单写入协调器、独立秘密 WebView、windows 直接 Credential Manager adapter；无需引入 keyring 的额外后端选择层。后端 API 已核验，实际跨进程持久化、跨用户拒绝和生产 WebView2 权限仍为执行验收。[CITED: https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Security/Credentials/fn.CredWriteW.html]

研究只做文档和只读探测；未安装包、创建生产源代码、写真实凭据或编译组合。以下“建议/待创建”是规划方案，不是既有实现或用户新增确认。[VERIFIED: 本次工具执行记录]

## Architectural Responsibility Map

以下按已确认 Rust 唯一领域核心分配职责；是实施建议。[VERIFIED: AGENTS.md:23] 原文：“Rust 核心承载唯一领域规则，IPC/REST/MCP 仅为适配器。”

| Capability | Primary Tier | Secondary Tier | Rationale |
|---|---|---|---|
| JSON 编辑、定位、冲突草稿 | 普通 WebView | 本地 worker | 输入体验；不决定是否允许提交 |
| 秘密输入与取消 | 独立可信 WebView | Rust 窗口所有者 | 秘密不进入 Monaco model、共享 store、广播 |
| 调用者、字段、预算、版本检查 | Rust application/domain | IPC adapter | adapter 提供运行时 caller，不信任客户端标签 |
| 唯一名称、修订/hash/audit 原子性 | SQLite repository | 单写入协调器 | 同库同事务；成功响应在 commit 之后 |
| 根密钥持久化 | Windows Credential Manager | Rust vault port | OS 用户范围，DB 只持有包裹材料 |
| DEK/字段加密与 AAD | Rust crypto port | SQLite | 加密在写事务前准备；事务内复核绑定版本和 epoch |

## Project Constraints (from AGENTS.md)

本节为项目指令摘录与执行映射。[VERIFIED: AGENTS.md:5-9,23-30,150-158]
- 图工具先行发现代码；FastCtx 批读本地资料；不足时再搜文本。此次图 search_graph 缺少项目参数，工具目录未暴露 list_projects；未据此声称无代码。项目指令明确原型仅演示。
- 使用 GSD 工作流；本次在父级 plan-phase 下研究，只写所属研究文件，不提交。
- 保留 docs、PROMPT.md 和无关未跟踪工作；生成内容用 apply_patch。远程 Write 实测返回无已连接设备，故依用户项目编辑规则回退。
- Tauri v2、SQLite、Monaco、Rust 唯一规则；秘密先声明、历史提升拒绝、vault 失败关闭、无 agent 秘密值/URL。
- WAL/FULL/foreign_keys/busy_timeout 回读、单 writer、短事务；恢复/导入留未来但不能引入第二写入者。
- REST 默认关闭、未来仅受控回环；MCP 只桥接；本阶段不创建 listener。
- 锁依赖、真实 Windows/WebView2/安装包证据；性能目标尚未实测，不能报告达标。
- Windows 版本、单用户、应用 ID 等继续作为规划假设；不虚构日期成本承诺。
- 无项目技能目录；agent-skills seam 返回空。这是本次 Test-Path 与 query 观察，不是所有全局技能不存在的断言。[VERIFIED: 本次环境探测]

<phase_requirements>
## Phase Requirements

需求文本逐字来自 REQUIREMENTS.md:12-21。[VERIFIED: .planning/REQUIREMENTS.md:12-21]

| ID | Description | Research Support |
|---|---|---|
| CORE-01 | 用户可在空间内创建唯一名称的 JSON 配置，并在重启后读到同一对象和正文。 | 01-01 tracer、唯一约束、真正退出读取 |
| CORE-02 | 用户保存配置时，正文、不可变修订、父修订、内容哈希和脱敏审计在同一事务提交；失败或进程崩溃只保留全部旧状态或全部新状态。 | guarded transaction、故障点子进程 |
| CORE-03 | 用户在两个客户端同时编辑同一配置时，过期 expected revision 在事务内被拒绝，并显示冲突而不覆盖。 | BEGIN IMMEDIATE + CAS、冲突保留草稿 |
| CORE-04 | 用户可在真实 Tauri WebView2 中离线使用 Monaco JSON 编辑、错误定位和保存；未授权 webview 无法调用高权限命令。 | 本地 workers、AppManifest、恶意窗口 invoke |
| SAFE-01 | 用户可在字段首次持久化前声明秘密并通过独立可信桌面对话框录入；编辑器与不可变历史仅含 SecretRef，历史明文字段提升默认拒绝。 | 单次可信请求、全历史路径检查、canary |
| SAFE-02 | 用户的根密钥由 Windows 用户范围 OS vault 保护，workspace DEK 被包裹后存库，秘密采用随机 nonce 与绑定上下文 AAD 的 AEAD。 | windows native vault、AES-GCM、上下文编码 |
| SAFE-03 | 用户遇到 vault locked/unavailable/denied/cancelled 或密文认证失败时得到明确错误，无明文降级或部分明文输出。 | typed port errors、篡改/错 key/缺 key、无部分提交 |
</phase_requirements>

## Standard Stack

版本已通过 npm view 或 crates.io 对应版本 API 读取；来源按官方文档核验，包合法性见下一节。所有表行是锁定候选，**尚无 Cargo/npm 组合解析与 native build 通过证据**。[VERIFIED: 本次 registry 查询] MEDIUM。

| 直接依赖/工具 | 精确候选 | 发布日期 | 用途及官方依据 |
|---|---|---|---|
| tauri / tauri-build | 2.11.5 / 2.6.3 | 07-01 / 06-17 | 桌面与 AppManifest；[Tauri releases](https://tauri.app/release/) |
| @tauri-apps/api / @tauri-apps/cli | 2.11.1 / 2.11.4 | 06-17 / 06-28 | IPC 与构建；同上 |
| react / react-dom | 19.2.8 / 19.2.8 | 07-21 | 最小工作台；[React](https://react.dev/learn/typescript) |
| monaco-editor | 0.56.0 | 07-20 | [固定 ESM 文档](https://raw.githubusercontent.com/microsoft/monaco-editor/v0.56.0/docs/integrate-esm.md) |
| typescript | 7.0.2 | 07-08 | 前端类型；React TypeScript 指南 |
| vite | 8.2.2 [WARNING: flagged as suspicious — verify before using.] | 08-20 | 官方来源；seam too-new，非恶意结论 |
| @vitejs/plugin-react | 6.1.1 [WARNING: flagged as suspicious — verify before using.] | 08-28 | [Vite 官方插件](https://vite.dev/plugins/)；peer vite ^8.0.0 |
| @types/react | 19.2.18 | 07-30 | React 官方 TS 指南 |
| @types/react-dom | 19.2.7 [WARNING: flagged as suspicious — verify before using.] | 09-03 | peer @types/react ^19.2.0 |
| sqlx | 0.9.0 | 05-21 | [固定 manifest](https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/Cargo.toml) |
| libsqlite3-sys | 0.37.0 | 03-15 | [固定 bundled header](https://raw.githubusercontent.com/rusqlite/rusqlite/v0.39.0/libsqlite3-sys/sqlite3/sqlite3.h)，引擎 3.51.3 |
| tokio / serde / serde_json | 1.53.1 / 1.0.229 / 1.0.151 | 07-20 / 07-18 / 07-20 | [Tokio](https://tokio.rs/tokio/tutorial)、[Serde](https://serde.rs/) |
| windows | 0.62.2 | 2025-10-06 | [Microsoft windows-rs](https://github.com/microsoft/windows-rs)，直接 OS adapter |
| aes-gcm / zeroize | 0.11.1 / 1.9.0 | 08-21 / 06-12 | [RustCrypto AEAD](https://raw.githubusercontent.com/RustCrypto/AEADs/aes-gcm-v0.11.1/aes-gcm/src/lib.rs)、[zeroize](https://github.com/RustCrypto/utils/tree/master/zeroize) |
| sha2 / getrandom | 0.11.0 / 0.4.3 | 03-25 / 06-17 | [RustCrypto](https://github.com/RustCrypto/hashes/tree/master/sha2)、[getrandom](https://github.com/rust-random/getrandom) |
| tauri-plugin-single-instance | 2.4.4 | 08-31 | [官方插件](https://v2.tauri.app/plugin/single-instance/)，最先注册、打开 DB 前获得所有权 |
| Rust | 1.94.0 MSVC | 03-05 | 官方 dist manifest 存在；SQLx 显式 MSRV 1.94.0 |
| Node / npm | 24.12.0 / 11.7.0 | 本机现有 | node 满足 Vite/plugin engines；固定现有版本而非全局 latest |

除 windows 的年份外，日期均为 2026。npm 发布日期用 registry time[version]，Rust 日期用 crates.io versions.created_at；它们证明发布，不证明可构建。[VERIFIED: 本次 registry 查询]

**安装与解析方案：** 首任务创建精确 package.json/Cargo.toml，再 npm install 生成唯一 package-lock.json、cargo generate-lockfile，之后 npm ci / cargo build --locked。生产 Rust 只启用 SQLx runtime-tokio/sqlite-bundled/migrate/macros；sys 精确 =0.37.0 bundled。不用宽泛 sqlite feature（它含 extension loading）。windows 仅需要 Win32_Foundation、Win32_Security_Credentials；其他功能按编译器反馈明确增加。[CITED: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/Cargo.toml] [CITED: https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Security/Credentials/fn.CredReadW.html]

无需组件库、状态管理库、REST/MCP/Argon2 或额外测试框架；Rust 自带测试、Node 内置测试及原生人工验收足够覆盖首阶段规划。此为缩小依赖面的工程建议。[ASSUMED: A1]

## Package Legitimacy Audit

seam 实测结果，下载为工具返回 weeklyDownloads，非安全保证；所有 npm 直接包 scripts.postinstall 查询为空，传递包仍须检查 lockfile。[VERIFIED: 本次 package-legitimacy 与 npm view]

| 包组 | registry | 首发/当前发布年龄信号 | 周下载范围 | Source Repo | Verdict/Disposition |
|---|---|---|---|---|---|
| react/react-dom/monaco-editor/api/cli/typescript/@types/react | npm | seam 日期 2026-06 至 07 | 2.0M–244M | React/Microsoft/Tauri/DefinitelyTyped 官方仓库 | OK；官方文档发现，核验通过 |
| vite | npm | 当前版本 2026-08-20，too-new | 158.6M | vitejs/vite | SUS；保留并明确核验门槛 |
| @vitejs/plugin-react | npm | 当前版本 2026-08-28，too-new | 74.7M | vitejs/vite-plugin-react | SUS；保留 |
| @types/react-dom | npm | 当前版本 2026-09-03，too-new | 118.5M | DefinitelyTyped/DefinitelyTyped | SUS；保留 |
| windows/aes-gcm/zeroize/sqlx/sys/tauri/tauri-build/tokio/serde/serde_json/sha2/getrandom | crates | 工具首发日期 2014–2021 | 0.87M–42.1M | 上表官方仓库 | 全部 OK |
| tauri-plugin-single-instance | crates | 2023-05-24 | 256296 | tauri-apps/plugins-workspace | OK |

**SLOP removed:** none。**SUS:** 三个 npm 包仅因 too-new；官方来源与下载信号明确，不解释为恶意。本轮不安装，也不额外询问用户。

研究代理的 developer 指令 <package_legitimacy_protocol> 明确要求：“The planner must add a checkpoint:human-verify task before installing this package.” 该指令随代理角色注入，**没有本次已读的独立 SKILL.md 路径/行号**，不能伪造出处。建议规划保留一个覆盖三个精确包、官方源、integrity、脚本的安装前核验 checkpoint；执行时按上层已授权范围及该时点实际风险处理，而非当前研究中启动审批。[VERIFIED: 本次角色指令与 seam 输出]

## Architecture Patterns

以下为满足 D-01–11 的具体实施方案；新文件、命令名、限制与状态尚待创建。[ASSUMED: A1]

### System Architecture Diagram

```mermaid
flowchart TD
  Editor[普通工作台 + 本地 JSON worker] --> IPC[受限配置 IPC]
  IPC --> Validate[caller / JSON / limits / refs 校验]
  Validate --> Secret{需要新秘密?}
  Secret -->|否| Queue[唯一 writer 队列]
  Secret -->|是| Dialog[Rust 创建独立可信 WebView]
  Dialog --> Vault[用户 Credential Manager 根密钥]
  Vault --> Crypto[DEK 与字段 AEAD / 内存 prepared handle]
  Crypto --> Queue
  Queue --> Check[短事务内 revision / epoch / 绑定复核]
  Check -->|过期| Conflict[冲突 / 保留草稿]
  Check -->|有效| Commit[(SQLite: 正文 + 修订 + 密文 + audit)]
  Commit --> SafeDTO[只含正文与 SecretRef 的响应]
  SafeDTO --> Editor
  Restart[新桌面进程] --> Read[(打开同一文件库)]
  Read --> SafeDTO
```

### Recommended Project Structure / Component Responsibilities

所有下列路径都是**待创建建议**，不是已存在源码路径。[ASSUMED: A1]

| 路径 | 职责 |
|---|---|
| src/editor/、src/secret-entry/ | 两个独立 HTML/模块入口；秘密页不 import Monaco/普通 store |
| src-tauri/src/domain/ | 安全文本、引用、expected revision、错误、预算与历史提升策略 |
| src-tauri/src/application/ | create/read/update、prepared secret request、事务用例 |
| src-tauri/src/adapters/tauri_ipc/ | 小 DTO、运行时 webview caller、授权 |
| src-tauri/src/infrastructure/sqlite/、migrations/ | 唯一 SQL 所有者、连接回读、atomic commit |
| src-tauri/src/infrastructure/vault/、crypto/ | Windows unsafe 小封装、AEAD、zeroize |
| src-tauri/tests/、scripts/ | 文件数据库/crash 子进程/原生验收记录 |

### SQLite 保存与 CAS

SQLx 0.9.0 提供 Pool::begin_with(statement: impl SqlSafeStr)；使用静态字面量 BEGIN IMMEDIATE，由 Transaction guard 管理取消与回滚，禁止裸 BEGIN 后未回滚就归还池连接。[CITED: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/sqlx-core/src/pool/mod.rs] SQLite 的 IMMEDIATE 提前获取写事务，仍可能 BUSY；单 writer 不代替事务内 revision 检查。[CITED: https://sqlite.org/lang_transaction.html]

建议流程：有界 parse/hash/加密准备→writer→事务内读取/比较 expected revision→参数化 CAS 更新当前指针→追加 immutable revision、parent、hash、成功审计及 prepared 密文→commit→响应。失败审计可另写脱敏拒绝事件，但不能与“业务全旧”断言混淆。退出停止接单、排空 writer、await pool.close；异步任务不得存活后再写入。[CITED: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/sqlx-core/src/pool/mod.rs]

项目规定的精确值原文为：
```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```
[VERIFIED: docs/02-technical-architecture.md:125-130]

每条新连接通过 after_connect 回读，不能只在迁移连接设置。查询实际 sqlite_version/source_id/compile_options；sys manifest 允许 >=0.30.1,<0.38.0，0.37.0 bundled header 为 3.51.3。引擎门槛以运行连接为准。[CITED: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/sqlx-sqlite/Cargo.toml] [CITED: https://raw.githubusercontent.com/rusqlite/rusqlite/v0.39.0/libsqlite3-sys/sqlite3/sqlite3.h]

### 独立可信窗口与首次声明

Tauri 注册的应用命令默认可被所有窗口调用；必须用 AppManifest::commands 加 permissions 显式限制。capability 的授权会合并，不能只在某个文件 deny 然后另一个广泛 allow。[CITED: https://v2.tauri.app/security/capabilities/]

建议普通窗口只获 create/read/update/request-secret；可信窗口仅获领取指定请求、提交、取消。两者无 create/eval/导航其他窗口权限，无通用 fs/sql/shell/reveal。Rust 创建固定本地 secret HTML，禁止远程导航和新窗口；runtime Webview 身份、所属窗口、请求随机 handle、目标 config/field/base revision、锁定 epoch、TTL 与单次使用一起验证。无客户端 trusted=true；无 URL 参数承载秘密/授权；不 emit_all 秘密，可信页面不使用 shared storage/opener。单窗口 label 本身不是完整授权。[ASSUMED: A1，依据 D-04–07 与 Tauri capabilities 的设计建议]

首次创建先分配配置 ID 与字段声明，可信输入只到 Rust 私有 DTO（不实现 Debug/Serialize），加密后暂存有界 prepared handle。最终保存事务才写 keyset/binding/ref/revision/audit。取消、窗口销毁、超时、版本变更清理 prepared 内存；无秘密明文临时文件/localStorage/Monaco undo。已有配置声明字段时查询全部保留修订（包括当前已删除的旧字段）；曾为普通明文即拒绝，不能只查当前 JSON。[ASSUMED: A1，实施 D-05]

### Windows vault 明确选择

使用 windows 0.62.2 的 Credentials API：CRED_TYPE_GENERIC，32-byte 根密钥放 CredentialBlob；CRED_PERSIST_LOCAL_MACHINE 表示本机同用户跨登录持久化，**不是** CRYPTPROTECT_LOCAL_MACHINE 的全机器解密范围。CredReadW 使用当前 token 的登录凭据集，返回的分配块必须 CredFree。[CITED: https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw] [CITED: https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credreadw]

建议 target 由应用 ID、安装数据集 ID、根 key version 组成，只在 vault 里保存 root。新库首次准备允许生成并 write/read-back；已有 keysets 而 CredRead 找不到对应 root 时必须 unavailable，**禁止自动重新生成替代旧 root**。vault 写与 SQLite 非分布式事务：root 先持久化，业务最后 SQLite commit；崩溃可留无害孤立 root，不允许提交指向未落 vault 的 keyset。禁止打印 readback 内容。[ASSUMED: A1]

Credential Manager 读写 API 不提供产品统一的“锁定弹框”。应用 locked/epoch 及用户取消由应用状态表达，真实 OS denied/unavailable 按 native error 映射，其他错误默认失败关闭；port fake 覆盖所有错误分支，但不冒称各分支都能由 OS 实际诱发。[CITED: https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credreadw] 该实现不能防御完全控制当前用户会话；这是项目明确剩余风险。[VERIFIED: docs/03-security-design.md:5] 原文：“不是宣称抵抗已完全控制当前用户会话、管理员、调试器或内核的攻击者。”

### 加密及正文编码

AES-256-GCM 使用 32-byte key、12-byte nonce、16-byte tag；0.11.1 已改用 Generate/Nonce::generate 示例，不复制 0.10 的 generate_nonce 代码。建议直接 getrandom::fill 填固定字节数组并处理 RNG 错误；分配式 decrypt 全部验证完成后才使用结果，失败不返回部分值。[CITED: https://raw.githubusercontent.com/RustCrypto/AEADs/aes-gcm-v0.11.1/aes-gcm/src/lib.rs] [CITED: https://github.com/rust-random/getrandom]

AAD 项目原文：“app_id | schema_version | workspace_id | config_id | field_path | keyset_id | secret_generation”。[VERIFIED: docs/03-security-design.md:59-63] 建议编码成固定字段顺序、带类型的 JSON 数组字节（此阶段不实现 REST ETag canonical CBOR），不裸分隔拼接；wrap AAD 另带 purpose，使用独立随机 nonce。秘密 nonce 与 keyset 加唯一约束并在随机碰撞时拒绝/重试；事务内复核 generation 与 epoch。[ASSUMED: A1]

建议边界：UTF-8，IPC 拒绝不配对 UTF-16 surrogate；保存保留正文空白/换行，hash 对实际保存 UTF-8 字节计算；空串/空白、BOM、重复对象 key、无效 JSON 拒绝，合法 JSON 标量/null/数组允许，可信新秘密声明仅支持对象字段路径，数组内部声明本阶段拒绝。名称 trim 后 1–128 Unicode scalar，禁止控制字符，区分大小写与不做隐式 Unicode normalization；同空间用 SQLite UNIQUE 固定同一语义。正文 <=1 MiB、嵌套 <=64、单秘密 <=64 KiB、每配置声明 <=64、可信请求 TTL 5分钟、全局 prepared 总内存 <=8 MiB、队列 <=64；这些为可调整工程预算，尚未性能实测。[ASSUMED: A2]

重复保存建议相同字节与引用且 expected revision 当前时返回当前修订（不新建成功 audit）；旧 expected revision 即使内容相同仍先报冲突；UI 保存 pending 禁止重复发起，响应 revision 回写当前 buffer 基线；失败保留草稿。[ASSUMED: A2]

## Don't Hand-Roll

| 问题 | 不自建 | 使用 |
|---|---|---|
| 加密/RNG/hash | AES、tag、PRNG | RustCrypto + getrandom；[官方 AEAD](https://raw.githubusercontent.com/RustCrypto/AEADs/aes-gcm-v0.11.1/aes-gcm/src/lib.rs) |
| OS 密钥持久化 | 数据库旁密钥文件、环境变量 | windows Credentials；[Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credreadw) |
| JSON 语法解析 | 自制 parser | serde_json；仅自定义 Visitor 拒绝重复 key/预算，[Serde](https://serde.rs/) |
| 事务取消/回滚 | 手写未配对 BEGIN/COMMIT | SQLx Transaction guard；[源码](https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/sqlx-core/src/pool/mod.rs) |
| workers | CDN/AMD loader | Monaco 固定 ESM 文档，editor + JSON 两 worker，[官方](https://raw.githubusercontent.com/microsoft/monaco-editor/v0.56.0/docs/integrate-esm.md) |

## Common Pitfalls

- 首 tracer 先接受声明秘密、后加密：污染 WAL/history 无法靠更新字段清除。首 tracer 拒绝秘密保存，后扩展完整路径。[VERIFIED: .planning/research/PITFALLS.md:11-21]
- 假可信 modal、广泛 capability、客户端自报 label：未形成窗口权限边界，必须运行反向 invoke。[CITED: https://v2.tauri.app/security/capabilities/]
- 事务中等待 vault/用户输入：拉长写锁且无法跨系统回滚，准备放前面，revision/epoch 复核放提交内。[VERIFIED: .planning/research/PITFALLS.md:35-43]
- 只查 current revision 决定历史提升：旧版本已有秘密仍残留；查询保留历史。[VERIFIED: .planning/research/PITFALLS.md:11-21]
- 缺 root 自动初始化、用 vault mock 代替 OS：旧密文永久不可恢复风险；缺 root 与新库必须区分。[ASSUMED: A1]
- SQLite 版本锁而未回读引擎、内存库证明 WAL、杀进程证明掉电：均超出证据能力；杀进程只证明 crash 边界，掉电耐久需要独立实验。[CITED: https://sqlite.org/wal.html]

## Code Examples

API 模式已经查看官方源码；下列函数包裹与名称为**待创建示意**，仍需 cargo check，不是已编译项目 API。[ASSUMED: A1]

```rust
// SQLx 0.9.0 Pool 源码支持静态 SQL 字面量；应用错误/查询由实现补全。
let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
// 事务内 SELECT 当前 revision；CAS 后检查 rows_affected == 1。
// 所有 bind 都使用参数化值；不可变修订、audit、ciphertext 同 tx。
tx.commit().await?;
```
[CITED: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/sqlx-core/src/pool/mod.rs]

```rust
// windows 0.62.2 的官方 API 形状：
// CredWriteW(credential: *const CREDENTIALW, flags: u32) -> Result<()>
// CredReadW(targetname, CRED_TYPE, Option<u32>, *mut *mut CREDENTIALW) -> Result<()>
// 调用者需保证 UTF-16 target 与 blob 指针活到调用返回；读取块用 RAII CredFree。
```
[CITED: https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Security/Credentials/fn.CredWriteW.html]
[CITED: https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Security/Credentials/fn.CredReadW.html]

## State of the Art

| 旧示例风险 | 本阶段动作 | 来源 |
|---|---|---|
| tauri invoke_handler 自动安全 | AppManifest commands + 明确权限 + runtime caller | [Tauri](https://v2.tauri.app/security/capabilities/) |
| aes-gcm 0.10 RNG API 直接复制 | 按 0.11.1 API 或 getrandom::fill 构建固定数组 | [固定源码](https://raw.githubusercontent.com/RustCrypto/AEADs/aes-gcm-v0.11.1/aes-gcm/src/lib.rs) |
| SQLx sqlite feature/旧 MSRV | 0.9 + sqlite-bundled，Rust >=1.94，精确 sys | [manifest](https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/Cargo.toml) |
| ASVS V2=Authentication 等旧编号 | 固定 ASVS 5.0.0；认证 V6、授权 V8、密码学 V11 | [OWASP 5.0](https://owasp.org/www-project-application-security-verification-standard/) |

## Test Harness and Native Evidence

配置原文：“"nyquist_validation": false”，因此省略 Nyquist Validation Architecture；保留需求必要测试设计。“"security_enforcement": true”。[VERIFIED: .planning/config.json:24,47]

全部测试文件与命令为待创建方案；首次执行必须验证 test count 非零，不能用不存在的过滤器产生零测试绿灯。[ASSUMED: A1]

| 需求 | 必需证据 | 拟定检查 |
|---|---|---|
| CORE-01 | 唯一名称、落文件、真退出、另进程读取 | cargo test --locked --test persistence；Windows UI 两次启动 |
| CORE-02 | 每条写入故障点、commit 前/后硬退出 | cargo test --locked --test crash_atomicity；受控测试子进程，重开并校验 revision/hash/parent/audit/binding 一致 |
| CORE-03 | 两个 caller 同 base revision，恰一成功 | cargo test --locked --test revision_conflict；失败草稿真实 UI 保留 |
| CORE-04 | 生产 WebView2 断网 JSON worker、错误行列；未授权窗直接 invoke | npm run build；cargo build --locked；真机离线清缓存；测试构建创建无权限窗口 |
| SAFE-01 | 历史提升拒绝、秘密不进 model/普通 DTO/history | cargo test --locked --test secret_boundary；对象旧字段删除再声明反例 |
| SAFE-02 | native vault 写/读/重启、另一用户不可读、包裹 DEK | cargo test --locked --test windows_vault -- --ignored --test-threads=1；专用随机测试 namespace，finally 清理 |
| SAFE-03 | fake port 各状态 + native 已验证错误 + tag/AAD/nonce/key 篡改 | cargo test --locked --test crypto_fail_closed；不混淆 fake 与 OS 结果 |
| 持续约束 | canary 扫描现有全部出口 | 测试进程内生成 canary，成功/拒绝/崩溃后扫描 DB/WAL/SHM/history/log/error/普通 DTO；不将 canary 放命令行 |

01-04 应生成机器可读证据（app/commit/build hash、OS/WebView2、SQLite version/source/options/逐连接 PRAGMA、测试名、故障点、结果），另附原生操作记录。保存前 kill、事务各写点 kill、commit 后响应前 kill 均覆盖；重试未知结果先读取状态，禁止静默覆盖。断网必须真实禁网/受控防火墙验证本地资产，无 CDN 或 remote schema；不将浏览器模拟 offline 等同 Windows 包离线验收。[ASSUMED: A1]

### 建议四个可执行计划

1. **01-01 tracer**：依赖核验/工具链后，以一个完整任务创建最小受限 UI→IPC→Rust→文件 DB→读取；Monaco、本地 worker、单实例所有权、SecretRef 边界、唯一名称/初始修订一并闭合；非秘密真实重启演示。避免先建立大量空 layer。
2. **01-02 保存扩展**：update、immutable history/hash/audit、transaction CAS、重复保存、故障注入与冲突 UI；磁盘库并发测试。
3. **01-03 秘密扩展**：可信窗口→Windows root→DEK/AEAD→prepared handle→同事务保存；历史提升拒绝、epoch/TTL/cancel、错误映射及 canary。
4. **01-04 原生闭环**：真实 WebView2/CSP/断网、越权窗、vault 跨进程/跨用户、崩溃恢复；所有已有出口证据汇总，缺 native 证据则需求保持未完成。

上述划分依据 tracer-first 边界与四候选计划，任务名称是建议。[VERIFIED: .planning/ROADMAP.md:38-44] [ASSUMED: A1]

## Security Domain

采用 **ASVS 5.0.0**，不用模板里的旧类别编号；以下是对本地桌面的相关控制映射，不声称完成 Web 应用认证。[CITED: https://owasp.org/www-project-application-security-verification-standard/]

| ASVS 5.0 category | Applies | 本阶段控制 |
|---|---|---|
| V1 Encoding/Sanitization、V2 Validation/Business Logic | 是 | 参数化 SQL、JSON duplicate/depth/size、事务 CAS |
| V3 Web Frontend Security | 是 | 本地 CSP、无危险 HTML、独立可信入口 |
| V6 Authentication | 部分 | OS 用户凭据；不引入账号/登录服务器 |
| V7 Session Management | 部分 | 可信请求 TTL/单次绑定/epoch；完整锁屏事件 Phase 2 |
| V8 Authorization | 是 | 命令、config、字段级权限；不信任自报身份 |
| V11 Cryptography | 是 | AEAD、随机 nonce、AAD、根/DEK 分离、失败关闭 |
| V14 Data Protection、V15 Architecture、V16 Logging/Errors | 是 | SecretRef、端口隔离、白名单、canary |

类别名称由 OWASP v5.0.0 官方目录核验；V8 与 V11 正文已打开。[CITED: https://github.com/OWASP/ASVS/tree/v5.0.0/5.0/en]
[CITED: https://raw.githubusercontent.com/OWASP/ASVS/v5.0.0/5.0/en/0x17-V8-Authorization.md]
[CITED: https://raw.githubusercontent.com/OWASP/ASVS/v5.0.0/5.0/en/0x20-V11-Cryptography.md]

| Threat / STRIDE | Mitigation |
|---|---|
| Spoofing / 越权窗口 | runtime caller + capability + request 绑定 |
| Tampering / 旧修订、跨字段密文 | transaction CAS + AAD +认证后使用 |
| Information disclosure / log、WAL | 明文不进入普通持久化/DTO；canary |
| DoS / 深 JSON、写锁等待 | size/depth/队列上限、busy_timeout、有界工作 |
| Repudiation / 假成功 | commit 后响应、同事务脱敏 audit |

此威胁映射为 docs/03 威胁模型的实施方案。[VERIFIED: docs/03-security-design.md:9-18]

## Environment Availability

| 依赖 | 实测可用性 | 版本/证据 | 执行计划处理 |
|---|---|---|---|
| Node/npm | 可用 | 24.12.0 /11.7.0 | 固定现有版本，lockfile |
| Rust/Cargo | 可用但低于目标 | 1.92.0 | 安装并固定 1.94.0 MSVC；本轮未安装 |
| Visual Studio Build Tools | 安装被 vswhere 检出 | VS2022 VC component；cl 不在普通 shell PATH | 通过开发环境或 Tauri 构建验证 SDK/linker，检测不等于 build 成功 |
| WebView2 | registry 可读 | 152.0.4191.66 | 原生运行时再次回读、禁网验收 |
| Context7 | MCP 未暴露，ctx7 命令未找到 | research-plan 指定 context7 | 回退官方 web/source 并缓存 MEDIUM digest |
| 原生测试框架 | 本轮未安装/未证明 | Rust 自带 test + PowerShell可执行 | GUI 用真实人工记录；不伪称桌面自动化就绪 |

[VERIFIED: 本次 Get-Command/version、vswhere、EdgeUpdate registry 探测] Rust 1.94.0 官方 manifest 日期 2026-03-05；SQLx 固定 manifest 明确要求该 MSRV，不基于缺失版本列表推断不兼容。[CITED: https://static.rust-lang.org/dist/channel-rust-1.94.0.toml] [CITED: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/Cargo.toml]

## Assumptions Log

| # | Claim/建议 | Section | Risk if Wrong |
|---|---|---|---|
| A1 | 待创建结构/测试名、prepared handle/入口协议、首阶段最小依赖与四计划方案 | Architecture/Tests | 计划需固定具体契约并编译/native 验证，不得当已有 API |
| A2 | 名称大小写/UTF-8/BOM/原文字节 hash、限制数值、仅对象字段声明、重复保存 no-op | Architecture | 可能不合实际 UX/数据；planner 明确记录预算与拒绝边界；它们是 D-裁量建议非用户确认承诺 |
| A3 | 所有锁定候选组成可用 Windows 构建 | Standard Stack | 尚未解析/编译，首 tracer 的前置构建必须关闭此假设 |

**A3 明确为 [ASSUMED]；依赖存在与 manifest 范围不能升级为组合成功。** Windows 支持范围/应用 ID 等原始假设保持 CONTEXT 的原状态，不新增发布承诺。

## Open Questions

- **RESOLVED（规划决定，执行证据待取得）— 工具链/依赖：** 01-01-PLAN.md 固定 Node/npm、Rust MSVC 与直接依赖版本，自动核验官方来源、完整性、脚本和组合兼容性，再生成锁文件并执行实际构建；01-03 对新增 crypto/windows 依赖复用同一预检。SUS 是包龄启发式，不是恶意证据，不为此单独增加审批循环。每次 native 验证核对源码/配置/锁文件/构建 flags/二进制指纹。A3“组合可用”仍须执行阶段构建和真机证明，本段不宣称已安装或通过。
- **RESOLVED（验证路径已确定，原生结果未通过）— vault/CSP/跨用户：** 01-03-PLAN.md 与 SKELETON.md 固定 Windows Credentials 后端、dataset/root-version single-flight、有效孤立 root 复用及实际加密 key 域的持久 nonce 预留；native 成功路径与注入错误分支分开记录。01-04-PLAN.md 要求 default-build WebView2 离线 worker/CSP、实际独立窗口权限和跨 Windows 用户拒绝的具体证据；缺少交互会话或未能诱发的原生错误保持 not-run，不把 mock/构建当验收。已核验官方 API 的研究证据保留，执行结果仍待取得。
- **RESOLVED（设计/裁量已冻结，非公开发布合同）— UI 与策略：** 使用已批准的 01-UI-SPEC.md 和 37 项 UI 覆盖，计划 must_haves 已逐项映射；SKELETON.md 固定名称比较、UTF-8/JSON 保真和资源预算。CORE-02 优先于此前相同正文 no-op 建议：每次接受保存产生新修订，UI 可抑制未变更动作；SAFE-01 优先于仅对象字段建议：支持 canonical JSON Pointer 的对象和数组字段。01-02 固定带持久成功凭据的只读结果查询，缺失凭据/重启丢失内存记录保持 unknown。这些是可审阅的规划选择，尚非实现成功或 Windows/应用 ID 的用户确认发布承诺。

## Sources

HIGH 的本地约束：本次已读 AGENTS、CONTEXT、REQUIREMENTS、ROADMAP、STATE、config、STACK/PITFALLS、docs/02 与 docs/03；所有既有离散值按上文原文引用。本次 package-legitimacy/registry 为工具观察，包名同时经上文官方来源发现。

MEDIUM 外部：上文逐条官方 URL；关键来源是 Microsoft WinCred + windows-rs、Tauri capability + permission、SQLx 固定 manifest/pool、SQLite transaction + bundled header/WAL、RustCrypto 固定源码、Monaco 固定 ESM、OWASP 5.0.0。

LOW：A1–A3 工程建议/未测组合；没有以训练记忆声明已验证事实。graph search 返回缺 project，现有图查询不足；项目非代码文档可直接 FastCtx 读取。

## Metadata

**Confidence breakdown:** stack MEDIUM（发布与范围已查，未编译）；architecture MEDIUM（约束明确、native 实验待做）；pitfalls MEDIUM（官方机制+项目边界，故障矩阵待运行）。
**Research date:** 2026-09-07；依赖动态信息建议执行前复核，架构结论 30 天内或约束变更时复核。
**Writing:** 远程 Write 无设备；按 AGENTS 使用 apply_patch，仅所属 RESEARCH.md；无提交。

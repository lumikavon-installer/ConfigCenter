# Project Research Summary

**Project:** ConfigCenter  
**Domain:** Windows 优先、单用户、本地离线配置资产与秘密管理桌面应用  
**Researched:** 2026-09-07  
**Confidence:** MEDIUM（研究综合；尚无生产实现或真机验收）

## Executive Summary

ConfigCenter 的核心是可靠保存、找回和受控复用配置，同时让秘密明文远离普通历史与自动化接口。四份研究共同支持既定的 Tauri v2 + Monaco + Rust + SQLite：一个桌面核心拥有领域状态和数据库写入权，桌面 IPC、REST、MCP 共享应用用例。现有浏览器原型只能表达交互意图，不能证明持久化、加密或桌面集成已经完成。

首阶段必须交付真实 Windows 上的 JSON 编辑、秘密预声明及独立可信录入、事务保存、退出与重启读取。先固定非秘密 DTO、SecretRef、事务内版本校验、审计和窗口权限，再扩展五格式、历史、资产生命周期、轮换、导入恢复、桌面行为与代理接口。REQUIREMENTS.md 的 53 条 v1/P0 要求全部保留；“最小切片”仅决定验证顺序，不缩减最终交付范围。

最主要风险是首次保存污染秘密历史、跨存储操作失去恢复路径、多个入口绕过同一授权与并发规则，以及以静态检查替代运行证据。对应门槛是秘密 canary 与未授权窗口反向测试、真实 SQLite 引擎回读、轮换/导入/恢复逐点崩溃演练，以及安装包和客户端矩阵。STACK 已用 rmcp 3.2.0 固定发布证据关闭“是否有 SDK 支持 MCP 2026-07-28”的研究问题；SDK 发布支持不等于 ConfigCenter 或目标宿主已通过协议验收。

## Key Findings

### Recommended Stack

沿用确认的桌面与存储选型。下列是 [STACK.md](STACK.md) 核验的已发布候选，完整依赖解析、构建和安装包仍是首阶段门槛。

| 技术 | 候选与关键约束 | 推荐理由 |
|---|---|---|
| Tauri | Rust runtime 2.11.5；JS API 2.11.1；CLI 2.11.4；tauri-build 2.6.3 | 原生窗口、托盘、单实例与按窗口授权；各包独立锁版 |
| React / TypeScript / Vite | React 与 DOM 19.2.8；TS 7.0.2；Vite 8.2.2 | 本地 UI 构建；React 插件 peerDependencies 待核验，Node 满足 ^20.19.0 或 >=22.12.0 |
| Monaco | 0.56.0 ESM，本地 workers | 离线编辑及 diff；必须在生产 CSP/WebView2 下验证 |
| Rust / SQLx / SQLite | Rust >=1.94.0；SQLx 0.9.0；libsqlite3-sys 精确 0.37.0，bundled SQLite 3.51.3 | SQLx 范围接受此 sys；引擎含 WAL-reset 修复，不能以 ORM 版本代替实际引擎证据 |
| MCP | rmcp / rmcp-macros 3.2.0；固定 2026-07-28 | 官方发布支持已核验；P0 仅启用 stdio 所需 features |
| 原生 vault 与密码学 | 明确 Windows 用户范围后端；根密钥 + 空间 DEK + AEAD；便携包 Argon2id | 后端和参数需专项设计；当前 keyring 4.x 不能照搬旧 feature 示例 |

Tokio 承载应用异步任务，Axum/Tower 在 REST 阶段引入；密码学、Schema 与可选前端状态库按需加入。禁止向 WebView 暴露通用 SQL/fs/shell。首阶段保存连接回读 sqlite_version/source ID、编译选项和 WAL/FULL/foreign_keys/busy_timeout；发布包再次回读，不宣称 bundled 3.51.3 是最新 SQLite。

### Expected Features

依据 [FEATURES.md](FEATURES.md) 与 [REQUIREMENTS.md](../REQUIREMENTS.md)，以下两组均为 P0：

- **基础能力：** 空间与配置组织、非秘密搜索/筛选/收藏/最近、五格式离线编辑、JSON Schema、未保存保护、不可变修订与任意两版 diff、恢复为新修订、事务并发、归档/回收站/永久清理、导入导出、托盘/静默自启/单实例、设置健康状态、键盘和安装验收。
- **差异化能力：** 首次保存前秘密声明、独立可信录入、OS 根密钥与可恢复轮换；明确区分普通脱敏导出、本机快照和含秘密便携包；默认关闭的 agent-safe REST/OpenAPI、MCP stdio、项目级 Skill。
- **P1/v2：** macOS/Linux、MCP Streamable HTTP、非 JSON 语义 Schema。项目文件/Git 同步和浏览器扩展为未决范围，不安排默认交付日期。
- **不加入：** 账号/云协作/公网接口、配置脚本执行、任意命令/路径/SQL、代理 reveal 或秘密 URL、通用密码运行时注入器。

dotenv 可编辑、导入、导出与校验；merge 暂禁用，导入规划前须解决 PRD 与 docs/07 冲突。Windows 10/11、单用户、五格式、应用 ID 和本机脚本客户端仍保留原始假设标记。

### Architecture Approach

采用 [ARCHITECTURE.md](ARCHITECTURE.md) 的单体 Rust 六边形结构：领域不依赖 Tauri/SQLx/Axum；应用层集中校验身份、scope、确认、版本、维护态与事务；适配器仅建立可信调用上下文并转换协议。先以模块划分，不为结构美观过早拆多个 crates。

| 组件 | 所有权与关键边界 |
|---|---|
| 普通编辑窗口 | 非秘密草稿、Monaco model、诊断和只读快照；秘密不进入普通缓存、事件或 undo |
| 独立秘密窗口 | 受核心控制的 label、专用命令、一次性绑定请求；普通 React modal 不构成隔离 |
| 应用层与领域 | Config/Revision/SecretRef、不变式、CAS、审计；提交成功后才返回“保存成功” |
| SQLite adapter | 唯一写协调器、短事务、有界读连接；事务内重验 revision、generation、key version/锁定 epoch |
| Vault/Crypto 与恢复协调器 | OS 根密钥、DEK、AEAD、锁定；跨 vault/数据库/文件操作采用可恢复状态机 |
| REST / MCP | REST 默认关闭且仅回环；stdio bridge 经用户 ACL 与 client grant 进入同一核心，不打开生产库 |
| 桌面生命周期 | 打开库前取得单实例；维护态统一阻止新写入；隐藏、静默唤醒与真正退出分别处理 |

导入使用不可变快照预检与单一 SQLite 提交点。恢复先验证候选库的业务与全部密码学可恢复性，再进入维护态、排空事务、关闭整个 pool、安全替换并回读。备份 inventory 与 root key version 必须进入轮换设计。

### Critical Pitfalls

综合 [PITFALLS.md](PITFALLS.md)，优先防止以下五类失败：

1. **秘密进入首版历史或普通 WebView。** 首次持久化前声明，可信独立录入，AppManifest/capability 显式限制；成功和失败链路都扫描 canary，历史明文字段默认拒绝直接提升。
2. **依赖版本被当作耐久性证明。** 精确锁定修复引擎并从真实连接回读；磁盘数据库验证短事务 CAS、竞争、崩溃和重启，内存库不能证明 WAL。
3. **导入、轮换和恢复只有成功路径。** 不可变 preview、单提交点、维护态和持久恢复阶段；验证所有保留备份的密钥依赖后才删除旧 key。
4. **代理桥成为第二后端或伪造确认。** 桥只传输；ACL 与 grant 各自验证；确认绑定调用者、参数摘要、版本、TTL 与单次使用，无法可靠确认则拒绝并转桌面。
5. **原型/插件调用被当作交付。** 安装包验证真实 OS 自启回读、静默启动、20 次并发单实例、退出、离线 workers、权限、性能和升级卸载。

## Implications for Roadmap

建议八个阶段；编号是研究建议，roadmapper 最终为每条需求指定恰好一个主阶段。安全、诊断、可访问性与故障测试贯穿各阶段，末阶段承担整体回归而非首次验证。

| 阶段 | 依赖与交付 | 需求主归属建议 | 防错与验收门槛 |
|---|---|---|---|
| 1 安全保存与重启读取 | 先打通 JSON、独立秘密录入、OS vault、IPC、事务保存与重启；锁定依赖 | CORE-01–04；SAFE-01–03/07；QUAL-02/06 | canary、非法 label invoke、vault 拒绝、提交崩溃、真实引擎回读、离线 worker；后续接口补 SAFE-07 出口回归 |
| 2 配置库、五格式与修订 | 在安全数据契约上完成组织/搜索、回收站、五格式、Schema、diff/恢复 | LIB-01–05；EDIT-01–05 | 冲突保留草稿、恢复新增修订、10 秒撤销/30 天清理、cleanup_pending、100 次窗口/model 循环 |
| 3 秘密会话与轮换 | 稳定引用后完成锁屏/睡眠/空闲锁定、generation 替换与可恢复轮换 | SAFE-04–06 | 旧引用隔离、锁定 epoch、每个崩溃点可恢复；先用备份 fixture 验证 inventory/旧 key 依赖 |
| 4 导入、导出与恢复 | 依赖版本/密钥状态机，完成五步导入、普通包、便携包和本机快照 | PORT-01–08 | dotenv 决策；不可变 preview/单 commit；源替换、篡改、KDF 预算、磁盘满与 Windows 替换中断；正式备份联合轮换验证 |
| 5 桌面常驻与健康 | 基础启动退出从 Phase 1 存在；此时统一托盘、自启、锁定与维护态 | DESK-01–04；QUAL-01 | 实际登录无闪窗、OS 禁用状态回读、20 次并发单实例、真实退出、维护时所有入口拒绝写入 |
| 6 REST 与 OpenAPI | 暴露稳定领域用例，固化自动化 DTO、scope、错误、ETag/幂等与 fileRef | REST-01–08 | 默认关闭/仅回环；Host/Origin/越权/旧 ETag/超大 body 不改状态；OpenAPI 3.1.2、Schema 2020-12 和完整操作矩阵 |
| 7 MCP stdio 与 Skill | 复用应用层和自动化契约，完成 ACL/grant、15 tools、四类 resources、三个 prompts、可靠确认 | MCP-01–06 | rmcp 3.2.0 × 2026-07-28 × 实际客户端矩阵；discover/元数据/schema/确认/EOF；无第二 writer/stdout 日志；P1 HTTP 不混入 |
| 8 Windows 发布验收 | 全部 P0 闭合后收口键盘/可访问性、参考性能、签名离线安装/升级/卸载 | QUAL-03–05；全 53 条回归 | 浏览器/mock/构建不能替代真机；签名缺失不得宣称 QUAL-05 完成 |

性能按原定义验收：4C/8GB/NVMe Windows 11，冷启动 P95 <=2.5s；10k 配置/100k 修订、20 字查询连续 30 次 P95 <=150ms；1 MiB UTF-8 编辑 60 秒输入 P95 <=50ms、滚动 >=45fps，记录 WebView2。以上均为目标。

### Phase Ordering Rationale

安全保存是所有能力的共同根；Phase 2 稳定业务契约，Phase 3/4 闭合密钥和数据恢复，Phase 5 使维护与常驻状态一致，Phase 6/7 才开放代理入口。REST 的排序是契约复用选择，并非 MCP 必须依赖 REST 网络服务。前期即建立单实例和退出骨架，不能等 Phase 5 才限制数据库所有权；Phase 3 先设计备份 inventory，Phase 4 再联合验证。

### Research Flags

- **需要专项研究：Phase 1** — Tauri 自定义命令权限、独立秘密窗口、Windows vault 后端、SQLx 精确解析与生产 worker/CSP。
- **需要专项研究：Phase 3/4** — OS 锁定事件、AEAD/KDF 参数、跨存储轮换、Windows 原子替换、备份 key inventory、导入格式保真及 dotenv 决策。
- **需要专项研究：Phase 5/7/8** — Windows 系统禁用自启语义；pipe 防冒充与 grant 绑定、宿主可靠确认；签名渠道和离线 WebView2 交付。
- **以标准模式规划：Phase 2/6** — 列表/CRUD/diff、事务 CAS、Axum REST/OpenAPI 有明确边界，无需重新广泛选型；仅对编辑 Schema 方言/解析器和跨接口版本语义补窄范围验证。
- 深入项在对应阶段使用 `$gsd-plan-phase --research-phase <N>`；研究结论不能替代阶段验收。

## Confidence Assessment

| Area | Confidence | Notes |
|---|---|---|
| Stack | MEDIUM | 官方发布、固定源码、注册表交叉核验；组合未解析编译，vault 后端未固定 |
| Features | 范围依据明确；外部观察 LOW | 本地 PRD/53 条要求可追溯；相邻产品仅有限官方资料，价值排序无用户访谈验证 |
| Architecture | LOW（外部工具分级） | 单核心与端口边界符合基线；窗口、pipe、恢复方案是待真机验证建议 |
| Pitfalls | MEDIUM | 官方缺陷/API 与项目不变式支持风险判断；无产品故障实验 |
| Overall | MEDIUM | 足以生成路线图；不足以宣称实现、安全、兼容或发布完成 |

### Gaps to Address

1. **协议证据已更新：** ARCHITECTURE/FEATURES/PROJECT 的“rmcp 是否支持”保留了较早未知；本综合以 STACK 固定 rmcp 3.2.0 发布 README/model.rs 为准关闭该子问题。仍开放目标客户端名单/版本、可靠确认与实际协议 conformance。
2. **首阶段锁定：** Windows vault 具体后端/解锁体验，Tauri 插件版本、TS/Vite React 插件兼容性、Rust 精确工具链和 SQLite 最终链接来源。
3. **版本与 Schema：** REST ETag 已包含 generation，MCP expectedRevision 与领域 CAS 必须等价覆盖秘密变更。REST schema 已指定 2020-12；编辑器绑定 Schema 的支持方言和离线引用策略仍需明确，不能把两者混同。
4. **导入格式：** dotenv merge 冲突；YAML/TOML 注释、排版、重复 key 与 round-trip 边界。默认禁用 dotenv merge 是暂定窄边界，不能写成用户已删需求。
5. **恢复与签名：** 备份 inventory/旧 key 保留、Windows 替换状态机、密码学参数预算、证书/签名渠道、离线 WebView2 与卸载保留数据策略需要具体方案和实验。
6. **假设与价值验证：** Windows 10/11、单设备单用户、应用 ID、五格式和本机脚本客户端尚为规划假设；发布承诺前确认。没有访谈、市场验证、成本或发布日期依据，不虚构承诺。

## Sources

### 本地范围与综合输入

- [PROJECT.md](../PROJECT.md)、[REQUIREMENTS.md](../REQUIREMENTS.md)：核心价值、53 条 P0、假设、非目标及验收边界。
- [STACK.md](STACK.md)、[FEATURES.md](FEATURES.md)、[ARCHITECTURE.md](ARCHITECTURE.md)、[PITFALLS.md](PITFALLS.md)：完整研究、固定版本证据和逐项来源；本文件是其综合，不宣称重新进行独立联网核验。
- [PRD](../../docs/01-product-requirements.md)、[架构](../../docs/02-technical-architecture.md)、[安全](../../docs/03-security-design.md)、[REST](../../docs/04-rest-api.md)、[Skill](../../docs/05-skill-design.md)、[MCP](../../docs/06-mcp-design.md)、[导入导出](../../docs/07-import-export.md)、[桌面](../../docs/08-desktop-behavior.md)：研究报告引用的权威设计基线。

### 官方技术证据（沿用来源报告 MEDIUM/LOW 分级）

- [Tauri 发布目录](https://tauri.app/release/)、[capabilities](https://v2.tauri.app/security/capabilities/)、[单实例](https://v2.tauri.app/plugin/single-instance/)、[自启](https://v2.tauri.app/plugin/autostart/)：版本和 OS/权限机制。
- [Monaco 0.56.0 ESM 文档](https://github.com/microsoft/monaco-editor/blob/v0.56.0/docs/integrate-esm.md)：本地 workers 构建方向。
- [SQLx 0.9.0 manifest](https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/Cargo.toml)、[SQLite driver manifest](https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.0/sqlx-sqlite/Cargo.toml)、[bundled sqlite3.h](https://raw.githubusercontent.com/rusqlite/rusqlite/v0.39.0/libsqlite3-sys/sqlite3/sqlite3.h)：MSRV、sys 范围与引擎版本。
- [SQLite WAL](https://sqlite.org/wal.html)、[3.51.3 release](https://sqlite.org/releaselog/3_51_3.html)、[Backup API](https://sqlite.org/backup.html)：WAL-reset 修复、并发与一致快照。
- [rmcp 3.2.0 release](https://github.com/modelcontextprotocol/rust-sdk/releases/tag/rmcp-v3.2.0)、[固定 README](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.2.0/README.md)、[model.rs](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.2.0/crates/rmcp/src/model.rs)、[MCP 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28)：已发布 SDK 支持与协议要求，均非本应用 conformance 证据。
- [Windows Named Pipe Security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)、[DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)、[keyring 4.2.0](https://docs.rs/keyring/4.2.0/keyring/)：OS 身份、用户范围与明确 vault 后端。
- [VS Code JSON](https://code.visualstudio.com/docs/languages/json)、[SOPS](https://getsops.io/)、[1Password secret references](https://www.1password.dev/cli/secret-references)：LOW 级有限生态观察，不作为范围变更或市场验证依据。

---
*Research completed: 2026-09-07*  
*Ready for roadmap: yes；实现与验收尚未开始。*


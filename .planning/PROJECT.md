# ConfigCenter

## What This Is

面向个人开发者、运维与高级用户的本地优先配置管理桌面应用。通过 Tauri v2、Monaco Editor 与 SQLite 统一管理 JSON、YAML、TOML、dotenv 和纯文本配置，让用户在桌面完成编辑、版本追踪、秘密管理和备份，并让本地工具通过受控 REST/MCP 复用同一能力。

## Core Value

用户能够可靠地保存、找回和复用配置，同时秘密明文不会进入普通配置历史或自动化接口。

## Requirements

### Validated

- Phase 1 — CORE-01/02/03/04：真实 Windows 默认构建已记录离线 JSON 编辑、唯一创建、原子修订、重启读取与并发冲突证据。
- Phase 1 — SAFE-01/02/03：可信秘密录入、SecretRef-only 历史、Windows 用户范围 vault、AEAD 绑定和失败关闭证据已通过最终验证。
- Phase 1 的 41 条人工观察、18 条响应式测量和 6 条对比度测量已记录；自动证据与最终门禁均通过。证据边界仍不包含安装签名、性能、REST 或 MCP。

### Active

- [ ] 配置空间、唯一名称、标签、收藏、最近使用、搜索、归档及回收站。
- [ ] 本地离线 Monaco 五种格式编辑、校验、JSON Schema、未保存保护（Phase 1 已验证 JSON 基础路径）。
- [ ] 修订 diff、恢复为新版本及跨阶段的完整历史工作流（Phase 1 已验证原子修订、审计与乐观并发）。
- [ ] 秘密锁定、缓存生命周期、替换 generation 与可恢复根密钥轮换（Phase 1 已验证预声明、可信录入、用户范围 vault 与 AEAD）。
- [ ] 导入预检与冲突预览、单事务提交、普通导出、便携加密导出、本机备份恢复。
- [ ] 托盘、默认关闭的静默自启、单实例、真实系统状态回读。
- [ ] 默认关闭的回环 REST、agent-safe OpenAPI、MCP stdio 与项目 Skill。
- [ ] 性能、可访问性、安装包和真实 Windows/WebView2/OS vault 验收。

### Out of Scope

- P0 账号、团队协作、云同步、在线托管、公网 API：PRD 明确排除。
- 执行配置中的脚本/表达式、任意 SQL/文件/命令接口、代理秘密 reveal：违背产品安全边界。
- macOS/Linux、MCP Streamable HTTP、非 JSON 语义 Schema：原文 P1 范围。
- 项目文件自动同步、Git 双向同步、浏览器扩展：开放问题，按当前中心库存储和显式导出边界延期。

## Context

权威输入为 docs/README.md 与 docs/01 至 09 文档及 quality-checklist.md，基线日期 2026-09-04。保留原始 docs，不将新规划推断写回为用户已确认决策。当前目录无生产 package/Cargo 工程；初始化检查因浏览器原型报告 has_existing_code，按文档驱动 greenfield 规划。

术语：领域 workspace 在中文 UI 称为空间；revisionId 是不可变修订；REST ETag 包含 revision、内容 hash、秘密 generation；archived 仅隐藏，deleted 才进入回收站。

## Constraints

- **确认的技术**：Tauri v2、SQLite3、Monaco；Rust 核心承载唯一领域规则，IPC/REST/MCP 仅为适配器。
- **安全**：秘密首次持久化前声明；历史明文提升默认拒绝。根密钥只在 OS 安全存储；普通 DTO/历史只保留引用；agent 路径无秘密值或秘密 URL。vault 不可用时失败关闭。
- **可靠性**：SQLite WAL/FULL/foreign_keys/busy_timeout 回读，单写入器，短事务；导入唯一提交点为 SQLite；恢复前排空并关闭连接池，校验业务与密码学可恢复性。
- **权限**：REST 默认关闭、仅 IP 字面量回环；token/scope/Host/Origin/限流/版本验证；MCP stdio 经用户 ACL grant 连接桌面核心，不新增数据库写入者。
- **交付**：锁定发布依赖和协议日期；真实 Windows 安装包与 WebView2 测试为交付门槛，静态或浏览器验证不可替代。
- **性能目标**：4C/8GB/NVMe Windows 11，冷启动 P95 <=2.5s；10k 配置/100k 修订搜索 P95 <=150ms，30 次；1 MiB 编辑输入 P95 <=50ms/滚动 >=45fps，60 秒。均尚未实测。
- **假设**：Windows 10/11、单设备单用户、应用 ID xyz.131494.configcenter、P0 五种格式、本机脚本客户端作为可修改规划假设；签名发布/公开格式冻结前关闭相关决策。
- **时间与预算**：未提供日期、成本或商业收入目标，不虚构承诺。

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Rust 六边形架构，React/TypeScript/Vite 前端 | docs/02 设计基线；共享用例和授权不变量 | Pending implementation |
| 首个阶段交付安全的配置保存/重启读取端到端切片 | 尽早验证 Monaco、IPC、SQLite、秘密边界的高风险连接 | Planning decision |
| Windows 优先、单用户，P1 平台延期 | docs/README 明确为假设；不是已确认产品承诺 | Assumption |
| dotenv 合并能力存在冲突 | README/PRD 限结构化格式，07 表允许按 key；实现前决定，暂以禁用 merge 的窄边界规划 | Open decision before import phase |
| MCP 2026-07-28 与 rmcp 兼容性需官方核验 | docs/06 指定协议；不能把文档日期当作 SDK 支持证据 | Research gate before MCP phase |
| 完成初始化与 Phase 1 规划后停止自动推进 | 本轮显式请求为 new-project 与 plan-phase，执行需进入 execute-phase | Scope |
| Phase 1 使用当前默认 Windows 构建作为人工验收身份 | 41 条观察、测量矩阵和最终证据验证绑定同一 production SHA；安装、签名和性能另行验收 | Validated evidence |

## Evolution

每个阶段转换时检查失效需求、将已交付且验证的能力移入 Validated、追加新需求与决策，并核对产品定义。每个里程碑结束时完整复查 Core Value、范围、假设与当前交付证据。

---
*Last updated: 2026-09-10 after Phase 1 verification*

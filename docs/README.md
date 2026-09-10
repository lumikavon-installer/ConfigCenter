# ConfigCenter 需求、方案与原型

> 文档基线：2026-09-04  
> 产品形态：Tauri v2 桌面应用；Windows 优先是待确认假设  
> 状态：设计基线，不代表生产实现已经完成

ConfigCenter 是面向个人开发者与高级用户的本地优先配置管理中心。它统一管理 JSON、YAML、TOML、`.env` 与纯文本配置，使用 SQLite 保存元数据和版本历史，使用操作系统安全存储保护根密钥，以 Monaco Editor 提供结构化编辑体验，并通过受控的 Tauri IPC、REST 与 MCP 接口复用同一领域能力。

## 阅读顺序

| 文档 | 说明 |
|---|---|
| [01-product-requirements.md](01-product-requirements.md) | 目标、范围、角色、用户故事、验收标准、版本路线 |
| [02-technical-architecture.md](02-technical-architecture.md) | 技术选型、分层、数据模型、运行时与部署方案 |
| [03-security-design.md](03-security-design.md) | 威胁模型、密钥层级、加密、审计与安全验收 |
| [04-rest-api.md](04-rest-api.md) | REST API、鉴权、并发控制、错误模型与 OpenAPI 约定 |
| [05-skill-design.md](05-skill-design.md) | 面向编码代理的 ConfigCenter Skill 契约 |
| [06-mcp-design.md](06-mcp-design.md) | MCP tools/resources/prompts、传输与秘密隔离 |
| [07-import-export.md](07-import-export.md) | 导入预检、冲突处理、原子提交、便携加密导出 |
| [08-desktop-behavior.md](08-desktop-behavior.md) | 托盘、关闭到托盘、静默自启、单实例与平台差异 |
| [09-prototype-spec.md](09-prototype-spec.md) | 信息架构、页面说明、状态与交互规范 |
| [prototype/wireframe.md](prototype/wireframe.md) | ASCII 线框图 |
| [prototype/index.html](prototype/index.html) | 可交互单文件原型 |
| [prototype/design-config.yaml](prototype/design-config.yaml) | 内部设计决策与 token |
| [quality-checklist.md](quality-checklist.md) | 文档、原型与实现阶段质量门禁 |

## 状态词汇

- `CONFIRMED`：用户原始任务明确要求的能力。
- `DESIGN DECISION`：本方案为形成可实现基线作出的技术决策，可通过 ADR 变更。
- `ASSUMPTION`：需要产品负责人确认；不得当作既定范围。
- `OPEN QUESTION`：尚无默认答案，进入实现前必须关闭或明确延期。

`CONFIRMED`：使用 Tauri V2、SQLite3、Monaco Editor，并设计托盘、开机静默自启、密钥加密、REST、导入导出、Skill、MCP 与 `docs/` 原型。

## DESIGN DECISION

- 单一 Rust 核心承载业务规则；Tauri IPC、REST、MCP 都是适配器，不各自实现数据语义。
- REST 默认关闭并仅监听 IP 字面量回环地址；MCP P0 使用 stdio，P1 的 Streamable HTTP 才复用该回环边界并执行 Host / Origin / 鉴权校验。
- 常规查询只返回脱敏配置。秘密明文不得进入日志、URL、MCP resource、prompt 或 tool result。
- SQLite 仅保存配置、版本、索引、审计和密文；应用根密钥保存在操作系统安全存储中。
- 导入先预检、再预览冲突、最后单事务提交；任何失败不得留下部分导入。
- 桌面窗口关闭默认转入托盘；“退出”是独立且明确的进程终止动作。

术语约定：领域对象使用 `workspace`，中文界面显示“空间”；`revisionId` 是不可变领域修订，REST ETag 是包含 revision、内容哈希与秘密 generation 的传输层并发令牌；`archived` 仅从活动列表隐藏，`deleted` 才进入回收站。

## ASSUMPTION

以下假设会影响实现，立项时应确认：

1. 首版为单设备、单用户，不含云同步与团队协作。
2. 首发平台为 Windows 10/11；macOS 与 Linux 列为 P1。
3. 产品暂名 `ConfigCenter`，应用标识建议为 `xyz.131494.configcenter`。
4. P0 支持 JSON、YAML、TOML、`.env` 与纯文本；复杂格式的语义合并只对 JSON/YAML/TOML 开放。
5. 浏览器扩展不是 P0 REST 客户端，仅支持本机脚本与显式授权的本地工具。

`DESIGN DECISION`：MCP P0 使用 stdio；Streamable HTTP 是 P1；实现锁定规范日期与 SDK 版本并运行兼容测试。

`OPEN QUESTION`：真实项目文件同步、Git 双向同步及浏览器扩展支持是否进入后续版本。

## 官方参考

核心参考来自 [Tauri v2 文档](https://v2.tauri.app/)、[SQLite 文档](https://sqlite.org/docs.html)、[Monaco Editor 官方仓库](https://github.com/microsoft/monaco-editor)、[MCP 规范](https://modelcontextprotocol.io/specification/latest)、[Microsoft DPAPI 文档](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) 与 [RFC Editor](https://www.rfc-editor.org/)。所有外部资料于 2026-09-04 核验。

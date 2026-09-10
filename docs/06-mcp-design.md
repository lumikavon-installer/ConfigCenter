# ConfigCenter MCP 接口设计

## 1. 设计原则

MCP 是自动化适配器，不是第二套业务后端。所有工具调用进入同一个 application service，并复用 REST/Tauri 的验证、版本、授权、事务与审计规则。

规范随时间变化较快。P0 固定 MCP `2026-07-28`，`server/discover` 返回 `supportedVersions`，并对目标客户端运行 conformance/兼容测试。本设计以 2026-09-04 核验到的 [固定版本规范](https://modelcontextprotocol.io/specification/2026-07-28) 为基线；升级必须显式变更版本矩阵。

## 2. 传输

### stdio（P0）

- 客户端启动 `configcenter-mcp` 子进程。
- stdin/stdout 每行一个 UTF-8 JSON-RPC 消息；stdout 只允许协议消息，日志写 stderr。
- stdio server 由宿主启动，权限来自父子进程通道和 OS ACL grant；需要连接桌面核心时使用 Windows named pipe / Unix domain socket 的用户 ACL 与受保护继承句柄，不把长期 bearer 放进环境变量。
- stdin 关闭触发优雅退出；异常重启不假装保留在途请求。

### Streamable HTTP（P1）

- endpoint：`POST http://127.0.0.1:{port}/mcp`。
- 与 REST 共用 listener 安全中间件，但 token/scope 独立。
- 只接受 POST；每请求携带 `MCP-Protocol-Version: 2026-07-28`、`Mcp-Method`，命名操作还带 `Mcp-Name`，并校验与正文一致。
- 每请求 `_meta.io.modelcontextprotocol/*` 携带客户端信息/能力；现代路径无 `initialize`、`initialized`、`Mcp-Session-Id` 或独立 GET 事件流。
- `Accept` 支持 `application/json` 与按该请求产生的 `text/event-stream`；需要用户输入时返回 MRTR `InputRequiredResult`，客户端以 `inputResponses` 重试原请求。
- legacy 客户端只在明确配置的兼容适配器中回退旧初始化/会话语义，不能与现代无会话状态混用。
- 只绑定 loopback，仍校验 Origin、Host 和逐请求鉴权。

MCP 官方传输文档定义 stdio 与 Streamable HTTP，并明确本地 HTTP 应防 DNS rebinding、验证 Origin 与认证连接。参见固定版本的 [stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio) 与 [Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http)。

## 3. Tools

所有 tool 使用 JSON Schema 2020-12 input/output schema；输入和输出都由服务端验证。

| Tool | 类型 | 输入摘要 | 输出摘要 | 确认 |
|---|---|---|---|---|
| `config_list` | read | filter,cursor,limit | 脱敏摘要列表 | 否 |
| `config_search` | read | query,filters | 匹配片段，不含秘密 | 否 |
| `config_get` | read | configId,revision? | 脱敏内容、revision | 否 |
| `config_validate` | read | configId?,format,content,schemaId? | 诊断列表 | 否 |
| `config_create` | write | metadata,nonSecretContent | 新 ID/revision | 展示摘要 |
| `config_update` | write | configId,expectedRevision,patch | 新 revision/diff | 覆盖或高影响变更确认 |
| `config_archive` | write | configId,expectedRevision | archived 状态/undoUntil | 必须确认 |
| `config_unarchive` | write | configId,expectedRevision | active 状态 | 必须确认 |
| `config_delete` | write | configId,expectedRevision | deleted 状态/undoUntil/purgeAfter | 必须确认 |
| `config_restore_deleted` | write | configId,expectedRevision | active 状态 | 必须确认 |
| `import_preview` | read | localFileRef,options | 冲突和诊断 | 文件选择由用户完成 |
| `import_commit` | write | previewId,decisions | 结果摘要 | 必须确认 |
| `export_create` | write | selection,includeSecrets=false | exportRef | 含秘密不允许走 agent |
| `secret_request_create` | write | configId,fieldPath,expectedRevision | requestId,status | 只通知可信 Tauri UI；无 URL |
| `secret_request_status` | read | requestId | pending/completed/expired/stale | 否 |

明确不提供：`secret_reveal`、`credential_get_value`、任意 SQL、任意路径读取、任意命令执行。

工具命名是跨 Skill/MCP 的规范名；归档仅在活动列表隐藏对象，删除才进入回收站。领域 `revisionId` 表示不可变业务修订，MCP mutation 用 `expectedRevision` 做乐观并发；REST 适配器把同一版本映射为强 ETag/`If-Match`。

## 4. Resources

| URI | 内容 |
|---|---|
| `configcenter://configs/{id}` | 当前脱敏配置 |
| `configcenter://configs/{id}/revisions/{rev}` | 脱敏历史修订 |
| `configcenter://schemas/{id}` | JSON Schema |
| `configcenter://workspaces/{id}/index` | 可见配置索引 |

resources 可进入模型上下文，因此其 audience annotation 不是保密机制。每次 read 重新鉴权，路径模板只接受 opaque ID，拒绝 `..`、绝对路径和编码绕过。

## 5. Prompts

| Prompt | 用途 | 参数 |
|---|---|---|
| `review_config_change` | 引导代理先读、校验、展示 diff | `configId`, `goal` |
| `prepare_environment` | 选择一组脱敏配置并生成应用步骤 | `workspaceId`, `target` |
| `review_import_conflicts` | 逐项解释预检冲突 | `previewId` |

prompt 参数不得接收密码、API key、access token、private key。秘密录入必须在 LLM 外完成。

## 6. 授权与确认

- token scope 映射到每个 tool/resource；server 不信任客户端或 tool annotation 自述。
- tool 调用前后记录脱敏审计；输出只含业务结果和 correlation ID。
- 删除、覆盖、导入提交、scope 扩大通过客户端确认或协议支持的多轮输入机制完成。
- 若客户端不支持可靠确认，工具返回 `CONFIRMATION_REQUIRED` 与可展示摘要，不直接执行。
- 秘密设置只在 ConfigCenter 主窗口的可信 Tauri dialog 中完成；MCP 只获得待处理 request ID。宿主和模型都不接收秘密 URL、秘密参数或 capability URL。

## 7. Rust 实现

```text
rmcp transport
  → McpAuthLayer
  → schema validation
  → tool handler adapter
  → application service
  → domain policy/repository/vault
```

推荐采用官方 [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk) 的发布版本，固定 `Cargo.lock`。不得依据 GitHub `main` 的未发布 API 编写方案；升级需跑协议 conformance、旧客户端兼容和 stdout 污染测试。

## 8. MCP 验收

- [ ] stdio stdout 零日志污染，消息分帧和优雅退出正确。
- [ ] 2026-07-28 的 discover、逐请求 `_meta`、header、POST/Accept、MRTR、无会话语义通过；旧版仅在兼容矩阵中回退。
- [ ] tools 输入输出 schema、scope、限流、超时、确认、审计均有测试。
- [ ] resources 只返回脱敏视图并通过路径穿越测试。
- [ ] prompts/form 输入无秘密字段；错误/结果无秘密。
- [ ] Streamable HTTP 非法 Origin/Host/header mismatch/无认证均被拒绝。
- [ ] tool 列表中不存在 reveal secret、任意 SQL/文件/命令工具。

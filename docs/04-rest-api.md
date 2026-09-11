# ConfigCenter REST API 设计

## 1. 边界与约定

- Base URL：`http://127.0.0.1:{ephemeral-port}/api/v1`。
- 默认关闭；端口由 OS 分配，运行时在桌面接口中心展示。
- 鉴权：`Authorization: Bearer <token>`；token 带 scope、到期时间和客户端标识。
- 写操作：`Content-Type: application/json` 或明确的 patch media type。
- 并发：资源响应带强 ETag；修改/删除要求 `If-Match`。
- 错误：`application/problem+json`，遵循 [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457.html)。
- OpenAPI：固定 `3.1.2` 和 JSON Schema 2020-12；提供 agent-safe 与 internal 两份受控视图。

## 2. Scope

| Scope | 能力 |
|---|---|
| `configs:read` | 读取脱敏配置、修订、Schema |
| `configs:write` | 创建和修改非秘密配置 |
| `configs:delete` | 归档/软删除/恢复 |
| `imports:write` | 创建预检和提交已确认导入 |
| `exports:read` | 仅导出非秘密配置；含秘密导出不属于 REST |
| `secrets:manage` | 发起本地秘密录入/删除会话，不返回明文 |
| `admin:interfaces` | 管理 token、REST/MCP 设置 |
| `admin:metadata` | 创建或修改空间与 Schema 元数据 |
| `audit:read` | 读取脱敏审计事件 |

## 3. 资源接口

### 3.1 配置

| 方法 | 路径 | Scope | 说明 |
|---|---|---|---|
| GET | `/configs` | `configs:read` | 搜索、筛选、分页，内容摘要脱敏 |
| POST | `/configs` | `configs:write` | 创建配置 |
| GET | `/configs/{configId}` | `configs:read` | 返回当前脱敏配置与 ETag |
| PATCH | `/configs/{configId}` | `configs:write` | JSON Merge Patch；必须 If-Match |
| DELETE | `/configs/{configId}` | `configs:delete` | 软删除到回收站；必须 If-Match |
| POST | `/configs/{configId}:restore` | `configs:delete` | 从回收站恢复对象；必须 If-Match |
| POST | `/configs/{configId}:archive` | `configs:delete` | 归档活动对象；必须 If-Match |
| POST | `/configs/{configId}:unarchive` | `configs:delete` | 取消归档；必须 If-Match |
| POST | `/configs/{configId}:validate` | `configs:read` | 校验候选内容，不落盘 |
| GET | `/configs/{configId}/revisions` | `configs:read` | 修订列表 |
| GET | `/configs/{configId}/revisions/{revisionId}` | `configs:read` | 脱敏历史内容 |
| POST | `/configs/{configId}/revisions/{revisionId}:restore` | `configs:write` | 恢复为新修订 |

列表查询参数：`q`、`workspaceId`、`format`、`tag`、`status`、`cursor`、`limit`。`limit` 默认 50，上限 200。

### 3.1.1 本轮已交付的只读切片

当前桌面应用只注册 `GET /api/v1/health/live` 和 `GET /api/v1/configs?space=...&name=...`。监听器默认开启，只绑定 `127.0.0.1:6329`（桌面界面可停止/重启）；本轮没有 REST 写入、导入、秘密或空间修改路由。

`GET /configs?space=...&name=...&jsonPath=...` 按空间与配置名称读取配置。`space` 接受空间 ID 或空间名称，`name` 为配置名称。无 `jsonPath` 时响应体即配置内容本身（JSON）；有 `jsonPath` 时响应体即所选字段值（JSON 裸值）；均不含配置 ID 等元数据（版本信息由 `ETag` 响应头承载）。YAML 配置会被转换为 JSON 后再投影/选择，因此同样支持 `jsonPath` 部分查询。`jsonPath` 采用冒号分隔：段间以半角 `:` 分隔，如 `app:database:host`；纯数字段为数组下标，如 `app:hosts:0`；点号属于键名的一部分（如 `app:db.name`）；最大 512 字节、32 段，不接受 `$` 前缀、递归下降、通配符、过滤器、切片或脚本，`:` 不得出现在键名中。`:` 在 URL 查询串中可明文出现，无需百分号编码。未命中为 `404 JSONPATH_NOT_FOUND`，语法错误为 `400 JSONPATH_INVALID`。

任何 `$configcenter.secretRef` 节点在完整读取和 JSONPath 投影前均替换为 `{"$configcenter":"redacted"}`；不会返回 secret ID、keyset ID、字段路径、generation 或明文。所有已交付响应设置 `Cache-Control: no-store`，`ETag` 为当前正文哈希的强 ETag。

### 3.2 Schema 与空间

| 方法 | 路径 | Scope | 说明 |
|---|---|---|---|
| GET | `/workspaces` | `configs:read` | 列出空间 |
| POST | `/workspaces` | `admin:metadata` | 创建空间 |
| GET | `/workspaces/{id}` | `configs:read` | 查询空间 |
| PATCH | `/workspaces/{id}` | `admin:metadata` | 修改空间；必须 If-Match |
| GET | `/schemas` | `configs:read` | 列出不可变 Schema 版本 |
| POST | `/schemas` | `admin:metadata` | 创建不可变 Schema 版本 |
| GET | `/schemas/{id}` | `configs:read` | 获取 Schema |

### 3.3 导入导出

| 方法 | 路径 | Scope | 说明 |
|---|---|---|---|
| POST | `/imports/previews` | `imports:write` | 使用可信 Tauri file picker 签发的短时 `fileRef` 或受限 multipart spool 生成预检 |
| GET | `/imports/previews/{id}` | `imports:write` | 返回格式、对象、冲突、错误和到期时间 |
| POST | `/imports/previews/{id}:commit` | `imports:write` | 提交冲突决策，单事务执行 |
| POST | `/exports` | `exports:read` | 仅创建 `includeSecrets=false` 的 agent-safe 导出任务 |
| GET | `/exports/{id}` | `exports:read` | 查询状态并获取短时本地下载引用 |

### 3.4 秘密录入会话

| 方法 | 路径 | Scope | 说明 |
|---|---|---|---|
| POST | `/configs/{id}/secret-requests` | `secrets:manage` | 带 If-Match 创建绑定 config/field/revision 的待处理请求，并通知可信 Tauri UI |
| GET | `/secret-requests/{id}` | `secrets:manage` | 返回 pending/completed/expired/stale，不返回 URL 或秘密 |
| DELETE | `/configs/{id}/secrets/{bindingId}` | `secrets:manage` | 带 If-Match 删除当前密文/binding；不操作逐条 vault 项 |

普通 OpenAPI 和 MCP 不出现 `secretValue` 或 secret URL schema。用户从托盘/应用通知打开可信 Tauri dialog，核对配置、字段与预期 revision 后直接调用内部 Rust 命令。

### 3.5 接口与健康

| 方法 | 路径 | 授权规则 | 说明 |
|---|---|---|---|
| GET | `/health/live` | 无 token；仅 loopback | 进程存活，无敏感详情 |
| GET | `/health/ready` | `admin:interfaces` | 数据库/vault/迁移就绪的脱敏状态 |
| GET | `/audit-events` | `audit:read` | 脱敏审计分页 |
| GET | `/openapi.json` | Bearer token（任一有效 Scope） | 按该 token 的 Scope 过滤 agent-safe 规范 |

### 3.6 Operation 安全矩阵

| 操作族 | 授权规则 | If-Match/Revision | Idempotency-Key | Origin |
|---|---|---|---|---|
| health/live | 无 token；仅 loopback | 否 | 否 | 非浏览器 |
| health/ready | `admin:interfaces` | 否 | 否 | 精确 allowlist |
| configs GET / validate | `configs:read` | 否 | 否 | 精确 allowlist |
| configs POST | `configs:write` | 不适用 | 必须 | 精确 allowlist |
| configs PATCH | `configs:write` | 必须 | 必须 | 精确 allowlist |
| configs archive/unarchive/DELETE/restore | `configs:delete` | 必须 | 必须 | 精确 allowlist |
| workspaces/schema read | `configs:read` | 否 | 否 | 精确 allowlist |
| workspaces/schema mutation | `admin:metadata` | 修改必须 | 必须 | 精确 allowlist |
| import preview/commit | `imports:write` | commit 含每项 revision | commit 必须 | 非浏览器或精确 allowlist |
| export | `exports:read` | selection snapshot | 必须 | 非浏览器或精确 allowlist |
| secret request/delete | `secrets:manage` | 必须 | 必须 | 精确 allowlist |
| audit | `audit:read` | 否 | 否 | 精确 allowlist |
| openapi | Bearer token（任一有效 Scope） | 否 | 否 | 精确 allowlist |

## 4. DTO 示例

```json
{
  "configId": "d7e6c4c6cc5a4ed4987914dd0d37ea32",
  "workspaceId": "4b40f12c13b64802aaf87693f081aa42",
  "name": "Local API",
  "format": "json",
  "content": {
    "app": {
      "database": {
        "host": "127.0.0.1",
        "password": {"$configcenter":"redacted"}
      }
    }
  },
  "revisionId": "7b1ac96a819a4de2967cdbbc808f943f"
}
```

响应头：`ETag: "aebfbe0ca5097f2a735c6b1eaf6f5cd6c3f9d9a5d5d74150f87224439d609a52"`。

PATCH：

```http
PATCH /api/v1/configs/cfg_01J... HTTP/1.1
Authorization: Bearer …
If-Match: "cfg-v7-K3..."
Content-Type: application/merge-patch+json

{"description":"本地调试服务"}
```

JSON Merge Patch 语义遵循 [RFC 7396](https://www.rfc-editor.org/rfc/rfc7396.html)。需要精确数组操作时另开 JSON Patch endpoint，不混用两种语义。

## 5. 错误模型

```json
{
  "type": "https://131494.xyz/problems/version-conflict",
  "title": "配置已被其他客户端修改",
  "status": 412,
  "detail": "重新读取当前版本并合并改动。",
  "instance": "/api/v1/configs/cfg_01J...",
  "code": "VERSION_CONFLICT",
  "correlationId": "corr_01J..."
}
```

| HTTP | code | 场景 |
|---|---|---|
| 400 | `INVALID_REQUEST` | Header/body/header mismatch、非法参数 |
| 401 | `AUTH_REQUIRED` | token 缺失/无效 |
| 403 | `SCOPE_DENIED` | scope/Origin/Host 拒绝 |
| 404 | `NOT_FOUND` | 资源不存在或不可见 |
| 409 | `NAME_CONFLICT` | 唯一约束冲突 |
| 412 | `VERSION_CONFLICT` | ETag 过期 |
| 413 | `PAYLOAD_TOO_LARGE` | 超过 body/file 上限 |
| 422 | `VALIDATION_FAILED` | 内容或业务规则失败 |
| 429 | `RATE_LIMITED` | 限流 |
| 503 | `VAULT_LOCKED` / `DB_BUSY` | 可恢复依赖未就绪 |

错误不得包含堆栈、本地绝对路径、请求正文、SQL、token 或秘密。

## 6. OpenAPI 骨架

```yaml
openapi: 3.1.2
info:
  title: ConfigCenter Agent-safe API
  version: 1.0.0
jsonSchemaDialect: https://json-schema.org/draft/2020-12/schema
servers:
  - url: http://127.0.0.1:{port}/api/v1
    variables:
      port: { default: "49152" }
components:
  securitySchemes:
    bearerAuth:
      type: http
      scheme: bearer
security:
  - bearerAuth: []
```

`servers.url` 由运行时生成，示例端口不是固定值。`writeOnly` 只是 Schema annotation，不能作为秘密保护机制，因此 agent-safe 规范直接移除原始秘密 operation。

## 7. 安全中间件顺序

```text
request-id → listener/Host → Origin/CORS → body limit → auth → scope
→ rate limit/timeout → schema validation → handler → response redaction → audit
```

## 8. REST 验收

- [ ] 规范通过 OpenAPI 3.1.2 validator。
- [ ] 外部网卡无法连接；固定端口被占用时不会外网监听或跳过认证。
- [ ] agent-safe schema/example 不含原始秘密字段。
- [ ] token 不出现在 URL、日志、审计、错误或 telemetry。
- [ ] 错 Origin/Host、无 token、旧 If-Match、超大 body 均有稳定错误。
- [ ] PATCH 的 `null` 删除语义、数组行为、幂等与冲突有 contract test。
- [ ] 所有响应中的秘密引用均脱敏且 `Cache-Control: no-store`。

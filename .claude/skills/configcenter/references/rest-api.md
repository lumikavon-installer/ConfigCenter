# ConfigCenter 本地 REST 接口摘要

来源：`src-tauri/src/rest.rs`（行为以代码为准）。基址 `http://127.0.0.1:6329/api/v1`，仅回环 IPv4 字面量。

## 认证与防护

- `Authorization: Bearer <token>`，令牌来自 `~/.configcenter/token.yml`（`token: ccr_...`，长度 16-256 可见 ASCII）。
- 令牌可在应用“本地接口”面板手动设置或重新生成；运行中的接口立即生效。
- `Host` 必须恰为 `127.0.0.1:6329`；`Origin` 不允许出现（或为 `http://127.0.0.1:6329`）。
- 限流 120 请求/60 秒（进程内滑动窗口），超限返回 429 RATE_LIMITED。
- 所有响应 `Cache-Control: no-store`；错误体为 problem+json：`{type,title,status,code,instance}`。
- 正文上限：`/configs` 2 MiB（应用校验 1 MiB），导入包 32 MiB。

## 端点

### GET /health/live

响应 `{"status":"live","apiVersion":"v1"}`。

### GET /configs?space=&name=[&jsonPath=]

- `space` 可用空间名称或 32 位小写十六进制 ID；`name` 为配置名称。
- 返回脱敏后的 JSON 内容（`$configcenter.secretRef` → `{"$configcenter":"redacted"}`）。
- `jsonPath` 为冒号分隔路径（`app:database:host`、`app:hosts:0`），仅 json/yaml。
- 响应头：`ETag: "<bodyHash>"`、`X-Revision-Id: <revisionId>`（后续写操作的 If-Match 值）。
- 404 NOT_FOUND；路径不存在 404 JSONPATH_NOT_FOUND；格式不支持 400 JSONPATH_UNSUPPORTED_FORMAT。

### POST /configs?space=&name=&format=

- `format` 仅 `json` | `yaml`；正文为 UTF-8 配置文本（≤1 MiB）。
- 同名配置返回 409 NAME_CONFLICT（新增与修改严格分离，新增不会覆盖）。
- 成功 201：`{"status":"committed","name","format","revisionId","bodyHash"}` + ETag。

### PATCH /configs?space=&name=

- 必须携带 `If-Match: "<revisionId>"`（或裸值）；缺失/非法 400，过期 412 REVISION_CONFLICT。
- 正文是单个操作 `{"jsonPath":"app:port","value":8080}` / `{"jsonPath":"app:x","op":"remove"}`，或多个操作 `{"patches":[...]}`（非空数组且不能有其他键）。
- `set` 可新增键或覆盖数组下标；`remove` 删除键或数组元素；路径父级不存在返回 404 JSONPATH_NOT_FOUND。
- 成功 200 同 POST 信封 + ETag。

### DELETE /configs?space=&name=

- 必须携带 `If-Match: "<revisionId>"`；成功 200 `{"status":"deleted","name","format"}`。
- 软删除：修订历史保留，之后读取返回 404；删除后可用同名再次新增（已验证）。

### GET /export

- 返回 `application/zip`，`Content-Disposition: attachment; filename="configcenter-export-<stamp>.zip"`。
- 归档含 `manifest.json`（`application/formatVersion/exportedAt/spaces[].configs[]`，含 `file`、`bodyHash`、`redacted`）与 `configs/<空间>/<配置>.<格式>` 条目。
- 秘密引用在归档中已脱敏标记，明文不落盘。

### POST /import/preview（Content-Type: application/zip）

- 只读预检，返回 `{"status":"previewed","sha256","bytes","spaces","counts"}`。
- `counts`：`spaces/spacesCreated/created/replaced/blocked/redacted`；空间 `action` 为 `existing`/`create`，配置 `action` 为 `create`/`replace`/`blocked`（`blocked` 带可选 `reason`）。
- 归档结构错误或版本不匹配 400 ARCHIVE_*；超过 32 MiB 413 ARCHIVE_LIMIT。

### POST /import/commit（Content-Type: application/zip）

- 可选 `If-Match: <sha256>`：与正文 sha256 不一致时 412 ARCHIVE_CHANGED（推荐始终携带预检的 sha256）。
- 唯一提交点为应用内 SQLite；成功 `{"status":"committed","created","replaced","blocked","spacesCreated","redacted","items"}`。
- 包含无法安全转换的秘密引用时对应条目 `blocked`，不阻断其余条目。

## 数据模型（响应字段）

- 空间：`{id, name}`；配置视图：`workspaceId/configId/name/format/body/revisionId/parentRevisionId/bodyHash/updatedAt`（REST 只暴露名称、格式、revisionId、bodyHash 等信封字段）。
- 修订不可变，每次写入生成新 revisionId；`parentRevisionId` 串联历史。

## 客户端约定

- Go/curl 直连时注意：不要发送 Origin；Host 用 `127.0.0.1:6329`；PATCH/DELETE 必带 If-Match。
- 本 skill 的 `scripts/configcenter.py` 已封装令牌读取、If-Match 自动取最新、确认门禁与错误提示，优先使用。

# ConfigCenter 技术架构方案

## 1. 架构目标

架构必须同时满足三点：桌面交互快速、本地数据可靠、自动化接口不绕过安全规则。实现上采用六边形架构：领域层定义唯一语义，应用层编排用例，基础设施层实现 SQLite、操作系统密钥库与文件 IO，Tauri IPC、REST 和 MCP 仅负责协议转换。

## 2. 推荐技术栈

| 层 | 选型 | 说明 |
|---|---|---|
| 桌面壳 | Tauri v2 + Rust | 系统托盘、窗口、单实例、自启、最小 capability |
| 前端 | React + TypeScript + Vite | 组件生态成熟；构建产物本地打包 |
| 编辑器 | Monaco Editor ESM | JSON/YAML/TOML/.env 编辑、diff、诊断 |
| 状态 | Zustand + TanStack Query | UI 状态与异步缓存分离；非硬性依赖 |
| 数据库 | SQLite + SQLx | Tokio 生态一致，支持迁移、事务与编译期查询检查 |
| REST | Axum + Tower | 与 MCP Rust SDK/Tokio 共享运行时和中间件 |
| MCP | 官方 Rust SDK `rmcp` | 锁定发布版本和协议日期，不跟随 `main` |
| Schema | Serde + schemars/jsonschema | DTO、JSON Schema 与校验 |
| 加密 | OS keyring + RustCrypto AEAD/Argon2 | 根密钥与数据库分离；便携导出信封加密 |
| 日志 | tracing | 字段白名单、敏感字段拒绝记录 |

版本号必须在实现时通过 lockfile 固定。本方案不把“latest”当作可复现依赖。

## 3. 逻辑架构

```mermaid
flowchart LR
    UI[React + Monaco] --> IPC[Tauri IPC Adapter]
    CLI[Local scripts] --> REST[Loopback REST Adapter]
    AGENT[Agent clients] --> MCP[MCP Adapter]

    IPC --> APP[Application Services]
    REST --> APP
    MCP --> APP

    APP --> DOMAIN[Domain Model + Policy]
    DOMAIN --> REPO[Repository Ports]
    DOMAIN --> VAULT[Secret Vault Port]
    DOMAIN --> FILES[Import/Export Port]
    DOMAIN --> EVENTS[Audit/Event Port]

    REPO --> SQLITE[(SQLite)]
    VAULT --> OSVAULT[OS Credential Store / DPAPI]
    FILES --> FS[User-selected files]
    EVENTS --> SQLITE
```

关键约束：

- adapter 不直接拼 SQL，不自行解密，不自行决定覆盖或冲突语义。
- 领域对象中的秘密用 `SecretRef` 表示，常规 DTO 永远不出现 `SecretString`。
- UI 不能通过通用文件系统或 shell 命令绕过用例层。
- REST/MCP 与 UI 保存调用同一个 `UpdateConfig` 用例，因此版本校验、审计和事务一致。

## 4. 进程与线程模型

单一桌面进程内包含：

1. Tauri 主线程：窗口、托盘和生命周期。
2. Tokio runtime：应用用例、Axum、MCP、异步 IO。
3. 数据库层：连接池 + 单写入协调器；读连接并发，写事务短小。
4. WebView：React UI；Monaco worker 为独立同源 worker。

REST 是 P0 的可选本地服务；Streamable HTTP MCP 是 P1 的可选服务，P0 MCP 固定使用 stdio。启动顺序为：加载最小设置 → 获取单实例 → 打开数据库并迁移 → 初始化 vault → 创建托盘 → 依据 `--silent` 决定是否显示窗口 → 按用户设置启动接口。

## 5. 模块划分

```text
src-tauri/src/
├── domain/
│   ├── config.rs          # Config、Revision、SecretRef、不变量
│   ├── import.rs          # 预检、冲突、提交计划
│   └── policy.rs          # 授权、脱敏、确认策略
├── application/
│   ├── commands.rs        # 用例 DTO 与 handler
│   ├── config_service.rs
│   ├── import_service.rs
│   └── secret_service.rs
├── infrastructure/
│   ├── sqlite/
│   ├── vault/
│   ├── crypto/
│   └── filesystem/
├── adapters/
│   ├── tauri_ipc/
│   ├── rest/
│   └── mcp/
├── desktop/
│   ├── tray.rs
│   ├── lifecycle.rs
│   └── autostart.rs
└── lib.rs
```

## 6. 数据模型

### 6.1 核心表

| 表 | 关键字段 | 约束 |
|---|---|---|
| `workspaces` | `id,name,description,created_at` | `name` 唯一 |
| `configs` | `id,workspace_id,name,format,status,current_revision_id,etag` | 空间内名称唯一 |
| `config_revisions` | `id,config_id,parent_id,content,content_hash,source,created_at` | 不可变；非秘密正文 |
| `keysets` | `id,workspace_id,wrapped_dek,wrap_nonce,root_key_version,algorithm` | 根密钥不入库；DEK 由根密钥包裹 |
| `secret_bindings` | `id,config_id,json_path,secret_ref,ciphertext,nonce,keyset_id,generation` | 当前秘密密文；明文禁止入库，generation 参与并发 |
| `tags` / `config_tags` | 标签与关联 | 级联规则明确 |
| `schemas` | `id,name,version,schema_json,hash` | 版本不可变 |
| `audit_events` | `id,actor,action,target_id,result,correlation_id,created_at` | 不记录正文/秘密/token |
| `settings` | `key,value,updated_at` | 只保存非秘密设置 |
| `import_jobs` | `id,state,manifest_hash,summary,created_at` | 不保存口令或明文秘密 |
| `client_grants` | `id,kind,token_digest,scopes,audience,expires_at,revoked_at` | 只存 token 摘要；stdio grant 不使用 bearer |

### 6.2 版本并发

- `etag = base64url(SHA-256(canonical-CBOR([config_id,current_revision_id,content_hash,secret_generation])))`，使用有类型/长度的规范编码，避免裸拼接歧义。
- 更新要求 `expected_revision_id` 或 HTTP `If-Match`。
- 事务内再次读取当前版本；不一致返回 `VERSION_CONFLICT`。
- 恢复历史版本等价于创建新修订。
- secret value 不保留历史；替换秘密增加 `generation` 并产生不含值的审计事件。恢复正文只恢复 secret reference，继续指向当前 generation。

## 7. SQLite 策略

每个连接初始化并回读：

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```

- WAL 允许读写并发，但仍只有一个 writer；写入通过应用内协调器串行化。
- 业务不变量放在同一数据库、同一事务中；不依赖跨多个 `ATTACH` 数据库原子性。
- `SQLITE_BUSY` 只做有界、带抖动重试，不无限等待。
- 保留 PASSIVE 自动 checkpoint；在空闲时根据监控决定 RESTART/TRUNCATE。
- 备份使用 SQLite Online Backup API 或 `VACUUM INTO`，不直接复制活跃主文件。
- 恢复先在临时库执行 `integrity_check`、`foreign_key_check`、迁移、全部 wrapped DEK 解包与 AEAD tag/AAD 验证。随后进入维护状态：停止 REST/MCP、拒绝新用例、排空事务、关闭整个连接池、确认单实例持有；在同目录使用平台安全替换 API，重新打开复核，失败则恢复旧副本。不得 rename/unlink 正被连接使用的数据库或遗漏 WAL/SHM。

SQLite 官方说明 WAL 下读写可并发但只有单写入者，`synchronous=FULL` 比 `NORMAL` 提供更强的掉电耐久语义；Online Backup API 可生成活动库的一致快照。参见 [WAL](https://sqlite.org/wal.html)、[PRAGMA](https://sqlite.org/pragma.html) 与 [Backup API](https://sqlite.org/backup.html)。

## 8. Monaco 集成

- 使用本地 `monaco-editor` ESM，不使用 AMD 或 CDN。
- Vite 中实现 `MonacoEnvironment.getWorker`；P0 仅打包 editor worker 与 JSON worker，其他语言按需注册 tokenizer/worker。
- 编辑器 model URI 使用稳定的 `configcenter://workspace/config.format`，切换时正确 dispose model、listener 和 editor。
- `show`、恢复窗口、面板尺寸变化后调用 `editor.layout()`。
- JSON Schema 由应用层提供只读 snapshot；保存时 Rust 服务端再次校验，不能信任前端诊断。
- Monaco 所在 webview 不授予 autostart、shell、全盘文件或秘密读取 capability。

Microsoft 官方 ESM 集成文档要求 Vite 配置 `getWorker`；Monaco 的 AMD 构建已弃用。参见 [Integrating the ESM version](https://github.com/microsoft/monaco-editor/blob/main/docs/integrate-esm.md) 与 [README](https://github.com/microsoft/monaco-editor/blob/main/README.md)。

## 9. Tauri 权限与窗口

- Rust 启用 `tray-icon` feature；托盘生命周期放 Rust 侧。
- `single-instance` 插件必须最先注册；回调重新验证第二实例参数。
- autostart 注册 `--silent`，主窗口配置为初始不可见，普通启动再显示，避免闪窗。
- `CloseRequested` 对主窗口执行 `prevent_close + hide`；托盘“退出”调用 `app.exit(0)`。
- `tauri.conf.json` 显式列出 capability；不使用 `windows:["*"]`、通用 shell 或全盘 fs scope。
- 自定义命令建立 AppManifest/permission，仅授权给需要的 window/webview label。

Tauri 官方文档确认托盘需要 `tray-icon` feature，autostart 可携带启动参数，capability 可按 window/webview label 授权。参见 [System Tray](https://v2.tauri.app/learn/system-tray/)、[Autostart](https://v2.tauri.app/plugin/autostart/)、[Single Instance](https://v2.tauri.app/plugin/single-instance/) 与 [Capabilities](https://v2.tauri.app/security/capabilities/)。

## 10. CSP 与前端边界

建议起点：

```text
default-src 'self';
script-src 'self';
style-src 'self' 'unsafe-inline';
img-src 'self' data: asset:;
font-src 'self';
worker-src 'self' blob:;
connect-src 'self' ipc:;
object-src 'none';
frame-src 'none';
base-uri 'none';
```

这不是最终白名单。Monaco 的样式与 worker 可能要求受控例外，必须以锁定版本的生产构建实测收紧；每一个 `unsafe-inline`、`blob:`、`data:` 都需留下原因。Tauri 只有显式配置后才启用 CSP，并建议避免远程脚本，参见 [Tauri CSP](https://v2.tauri.app/security/csp/)。

## 11. 错误与审计

领域错误稳定编码：`VALIDATION_FAILED`、`VERSION_CONFLICT`、`VAULT_LOCKED`、`SECRET_ACCESS_DENIED`、`IMPORT_CONFLICT`、`DB_BUSY`、`STORAGE_CORRUPT`、`INTERFACE_DISABLED`。

审计字段固定为 actor、action、target、result、timestamp、correlation ID、source adapter。禁止记录正文、请求体、Authorization、秘密、导出口令和解密后的值。

## 12. 测试策略

| 层 | 测试 |
|---|---|
| domain | 不变量、合并策略、脱敏、状态机 property tests |
| database | 迁移、连接 PRAGMA、并发、崩溃注入、备份恢复 |
| crypto | nonce、AAD 交换、篡改、轮换、KDF 上限、zeroize best-effort |
| adapters | IPC capability、REST contract、MCP conformance |
| desktop | 托盘、静默自启、单实例、升级/卸载 |
| frontend | Monaco 诊断、未保存保护、键盘、无障碍、窗口恢复布局 |
| security | canary secret、DNS rebinding、CSRF/CORS、路径穿越、日志脱敏 |

## 13. 发布门槛

- 锁定 Tauri、插件、Monaco、SQLite、MCP SDK 版本和协议日期。
- 真实签名安装包在目标 Windows + WebView2 版本验证，而非只跑浏览器原型。
- 生产安装包离线可用、无 CDN、无未解释 CSP violation。
- 外部网卡无法连接 REST/MCP；未认证、错误 Origin、旧 ETag 均无法变更状态。
- 密钥库不可用时 fail closed；普通备份/日志/错误中无 canary secret。

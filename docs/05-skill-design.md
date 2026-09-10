# ConfigCenter Agent Skill 设计

## 1. 目标

Skill 让编码代理安全地发现、验证和修改 ConfigCenter 中的非秘密配置。它不是秘密管理通道，也不允许代理直接读取 SQLite、操作系统 vault 或用户配置目录。

## 2. 包结构

```text
configcenter-skill/
├── SKILL.md
├── references/
│   ├── data-model.md
│   ├── safety-policy.md
│   └── examples.md
└── scripts/
    └── health-check.ps1
```

实际项目级 UI 原型 skill 见 `/.agents/skills/config-center-ui-prototype-designer/SKILL.md`。生产 ConfigCenter skill 应随客户端或独立包发布，并通过签名/哈希校验来源。

## 3. SKILL.md 建议契约

```markdown
---
name: configcenter
description: Read, validate, and safely update non-secret local configurations through ConfigCenter MCP or its agent-safe REST API.
---

# ConfigCenter

Use MCP first. Fall back to the agent-safe REST API only when MCP is unavailable.
Never read the SQLite database or OS credential store directly.

## Read flow
1. List/search configurations.
2. Read a redacted configuration and its revision/ETag.
3. Tell the user when secret references are present; never request their values.

## Write flow
1. Read current revision.
2. Validate the candidate without saving.
3. Show a concise diff and ask for confirmation when overwrite/delete/import is involved.
4. Submit with expected revision/ETag.
5. On conflict, stop and fetch the new version; never force overwrite.

## Secret boundary
- Never ask users to paste passwords, API keys, access tokens, or private keys in chat.
- Never put secrets in tool arguments, command lines, prompts, resources, results, logs, or examples.
- If a credential is needed, create a pending secret request and tell the user to open ConfigCenter. Never return or open a credential URL.
```

## 4. 操作路由

| 意图 | 首选 MCP | REST 回退 | 确认 |
|---|---|---|---|
| 搜索 | `config_search` | `GET /configs?q=` | 否 |
| 读取 | `config_get` | `GET /configs/{id}` | 否，始终脱敏 |
| 校验 | `config_validate` | `POST /configs/{id}:validate` | 否 |
| 创建 | `config_create` | `POST /configs` | 展示摘要 |
| 修改 | `config_update` | `PATCH /configs/{id}` | 展示 diff；高影响字段需确认 |
| 归档 | `config_archive` | `POST /configs/{id}:archive` | 必须确认，可撤销 |
| 取消归档 | `config_unarchive` | `POST /configs/{id}:unarchive` | 必须确认 |
| 删除到回收站 | `config_delete` | `DELETE /configs/{id}` | 必须确认，10 秒内可撤销 |
| 从回收站恢复 | `config_restore_deleted` | `POST /configs/{id}:restore` | 必须确认 |
| 导入预检 | `import_preview` | `POST /imports/previews` | 文件选择由用户完成 |
| 导入提交 | `import_commit` | `POST /imports/previews/{id}:commit` | 必须确认 |
| 导出 | `export_create` | `POST /exports` | 仅非秘密；含秘密只能在 Tauri UI 创建 |
| 设置秘密 | `secret_request_create` | secret request | 用户从桌面通知打开可信 Tauri dialog 完成 |

## 5. 安全规则

- 只使用 ConfigCenter 返回的 opaque ID，不猜测文件路径或 vault key。
- 不将 `configured=true` 解读为秘密可读。
- 不把掩码值写回配置，否则可能覆盖真实秘密。
- mutation 必带当前 `revisionId`/ETag；`revisionId` 是领域修订，REST ETag 是它连同内容哈希和秘密 generation 的传输层并发令牌；没有并发令牌时先读取。
- 对删除、覆盖、导入提交、扩大 scope、启用接口执行用户确认。
- tool 返回 `VAULT_LOCKED` 时引导用户打开桌面应用解锁，不反复重试。
- 验证/权限/并发失败保持原状态；恢复型后台任务若进入 `recovery_required`，必须如实返回该状态，不通过 shell 或文件写入绕过接口。

## 6. 示例对话行为

用户：“把本地 API 端口改成 8081。”

1. Skill 搜索精确配置，读取脱敏内容与 revision。
2. 只修改端口，调用 validate。
3. 展示 `PORT=3000 → PORT=8081`；用户确认后带 revision 更新。
4. 返回新 revision，不打印同配置中的 token 引用。

用户：“告诉我 API_TOKEN。”

Skill 拒绝通过代理读取明文，说明可在桌面密钥保险箱中管理；不调用任何 reveal 工具，因为该工具不应存在于 agent-safe 接口。

## 7. Skill 验收

- [ ] frontmatter 合法，description 能准确触发且不过度泛化。
- [ ] 文件中无真实 token、密码、私钥、数据库路径或机器特定信息。
- [ ] read/write/secret/conflict/error 流程清楚且引用已存在的工具。
- [ ] 所有写操作都有 revision/ETag；冲突不 force。
- [ ] 秘密不进入 prompt/tool args/tool result/resource/log。
- [ ] MCP 不可用时只回退 agent-safe REST，不直接读数据库。

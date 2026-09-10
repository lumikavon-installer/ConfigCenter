# ConfigCenter 导入导出方案

## 1. 支持矩阵

| 格式 | 导入 | 导出 | 语法校验 | 语义合并 |
|---|---|---|---|---|
| JSON | P0 | P0 | 是 | 是，按 JSON Pointer |
| YAML | P0 | P0 | 是 | 是，注释保真列为限制 |
| TOML | P0 | P0 | 是 | 是 |
| `.env` | P0 | P0 | 是 | 按 key，重复 key 显式报错 |
| plaintext | P0 | P0 | 编码/大小 | 否，只能替换/重命名/跳过 |
| ConfigCenter bundle | P0 | P0 | manifest + hash | 按对象 |

## 2. 导入状态机

```mermaid
stateDiagram-v2
    [*] --> Selected
    Selected --> Preflighting
    Preflighting --> Invalid: parse/limit/schema failure
    Preflighting --> PreviewReady
    PreviewReady --> AwaitingDecision: conflicts
    PreviewReady --> ReadyToCommit: no conflicts
    AwaitingDecision --> ReadyToCommit
    ReadyToCommit --> Committing
    Committing --> Completed
    Committing --> Failed: transaction rolled back
    Failed --> PreviewReady: retry after revalidation
```

预检只在隔离临时目录/内存中完成，不修改主库。preview 有短时 TTL，绑定调用者与 manifest hash；文件发生变化后必须重新预检。

## 3. 预检内容

- magic/version/media type/编码/外层文件大小/条目数/嵌套深度。
- fileRef 必须由可信 Tauri picker 签发并绑定调用者、规范路径、manifest hash 和 TTL；REST multipart 写入不可变受限 spool snapshot。
- 加密包先限制外层长度和 KDF 参数，再派生密钥并认证解密，最后以流式预算限制解压后总大小/压缩比。
- 默认拒绝 symlink、hardlink、device、Windows reparse point/ADS；路径规范化后检查重复和逃逸，落盘 no-follow。
- 每个配置的名称、格式、语法、Schema、重复 key、秘密引用完整性。
- 与现库的名称/ID/版本冲突。
- 便携加密包的 KDF 参数上限在 Argon2 分配前检查。
- 生成 preview 摘要，不记录文件正文或秘密。

## 4. 冲突策略

| 策略 | 说明 | 限制 |
|---|---|---|
| skip | 保留现有对象 | 默认安全选项 |
| rename | 生成用户可编辑新名称 | 必须再次校验唯一性 |
| replace | 以导入内容创建新修订 | 需确认，保留旧历史 |
| merge | 按字段/JSON Pointer 合并 | 仅结构化格式；展示逐字段 diff |

冲突决策必须包含 preview ID、对象 ID、期望当前 revision。commit 时事务内复核；现库变化则返回 stale preview，不按旧决策覆盖。

## 5. 原子提交

1. 打开 `BEGIN IMMEDIATE` 事务，让写冲突尽早暴露。
2. 再次验证 preview TTL/hash、当前 revision 和所有名称约束。
3. 创建/更新配置、修订、标签、秘密 binding 和审计草稿。
4. 在事务开始前确认 OS vault 中全局 `K_root` 可用；事务内生成 workspace DEK、写入 wrapped DEK、秘密密文与所有业务数据。
5. SQLite commit 是本次导入唯一业务提交点；失败完整回滚。首次初始化 `K_root` 后事务失败可能留下无业务引用的安装根密钥，这是安全的幂等基础设施状态，可在维护任务中清理。
6. 返回逐项结果、新 revision 和 correlation ID。

由于逐条秘密不写 OS vault，导入不需要跨 SQLite/vault 分布式事务；OS vault 只提供导入前已验证可用的安装根密钥。

## 6. 导出模式

### 普通导出

- 默认选择；包含配置、Schema、标签与可选历史。
- 所有秘密替换为 `configured`/reference metadata，不含密文、vault blob 或明文。
- manifest 含版本、创建时间、应用版本、对象 hash 和 format。

### 本机恢复备份

- 使用 Online Backup API / `VACUUM INTO` 获取一致 SQLite 快照。
- 本机备份中的 wrapped DEK 依赖对应 root key version。根密钥轮换前必须重包裹/验证所有保留备份，或明确作废；SQLite 完整性检查不等于密码学可恢复。
- 恢复进入维护状态：停 REST/MCP、排空请求、关闭连接池、同目录平台安全替换、重新打开验证，失败回滚旧副本。

### 便携加密导出

- 用户明确勾选“包含秘密”并二次确认。
- 使用 `03-security-design.md` 的 Argon2id + 随机 DEK + AEAD 信封。
- 不落盘临时明文；完成后在目标路径原子 rename。
- 导入成功后在目标机生成新的 OS 根密钥并重加密，不复用源机 DPAPI/vault blob。

## 7. Bundle manifest

```json
{
  "format": "configcenter.bundle",
  "version": 1,
  "createdAt": "2026-09-04T12:00:00Z",
  "containsSecrets": false,
  "kdf": null,
  "items": [
    {"id":"cfg_01J...","name":"Local API","format":"dotenv","sha256":"..."}
  ]
}
```

`containsSecrets` 是声明，不是信任依据；解析器仍根据结构和认证 tag 判断。

## 8. 验收

- [ ] 预检阶段数据库零变化；preview 到期或源文件变化后不能 commit。
- [ ] parse/schema/名称/vault/磁盘失败均不留下部分业务结果。
- [ ] stale revision 在 commit 时被拒绝。
- [ ] merge 结果逐字段可预览；plaintext 不显示虚假 merge 能力。
- [ ] 普通导出无明文秘密、密文或 OS vault blob。
- [ ] 错口令、tag/header/AAD 修改、截断、重排全部 fail closed。
- [ ] 同数据同口令两次加密导出得到不同密文。
- [ ] 恶意文件的大小、深度、条目、解压比、KDF 参数在高成本工作前受限。
- [ ] 备份恢复通过 integrity、foreign key、schema、hash 与业务不变量后才替换现库。
- [ ] 替换前所有 wrapped DEK 与秘密 AEAD tag/AAD 可解密；连接池已关闭，旧库可回滚。

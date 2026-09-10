# ConfigCenter 安全设计

## 1. 安全目标

ConfigCenter 保护三类资产：配置正文、与配置关联的秘密、可调用本地接口的能力令牌。设计目标是减少误泄露和跨接口越权，而不是宣称抵抗已完全控制当前用户会话、管理员、调试器或内核的攻击者。

## 2. 威胁模型

| 威胁 | 例子 | 防护 |
|---|---|---|
| 恶意网页访问 localhost | CSRF、DNS rebinding、探测固定端口 | IP 回环绑定、随机端口、bearer、Host/Origin、禁用默认 CORS |
| 同用户恶意进程 | 读取文件、抢占端口、调用接口 | OS vault、短时 token、单实例、最小 ACL；列为剩余风险 |
| 被攻陷的 WebView | 调用高权限 Tauri 命令 | capability 分窗授权、无通用 shell/fs、服务端重验 |
| 数据库泄露 | 复制 `configcenter.db` | 秘密为密文/引用，根密钥不在库中 |
| 日志/错误泄露 | 打印请求、环境变量、token | 白名单日志、结构化错误、敏感字段拒绝序列化 |
| 导入恶意文件 | 超大文件、深度炸弹、KDF DoS、路径穿越 | 大小/深度/KDF上限、纯数据解析、无执行、临时区隔离 |
| 密文替换 | 将 A 字段密文复制到 B 字段 | AEAD AAD 绑定应用/记录/字段/版本 |
| 丢失更新 | UI 与脚本同时修改 | ETag/expected revision、事务内复核 |

## 3. 信任边界

```text
Untrusted: imported files, editor text, REST/MCP inputs, second-instance args
    ↓ validate + authorize + size limit
Application service / domain policy
    ↓ typed repository/vault ports
Trusted local components: SQLite driver, OS vault adapter, crypto implementation
```

Rust 核心有完整系统权限，因此“写在 Rust”不是自动安全。每个命令仍需验证长度、枚举、路径、版本和授权；拒绝暴露“任意路径读写”“执行命令”“返回任意秘密”的通用接口。

## 4. 密钥层级

```text
OS credential store（Windows 首选 CRED_TYPE_GENERIC 或用户范围 DPAPI）
└── K_root：随机 256-bit 应用根密钥
    └── wrap(workspace_DEK，wrapped 结果保存在 SQLite keysets)
        └── AEAD(secret_value, AAD)
```

- `K_root` 首次需要时由系统 CSPRNG 生成，不由用户口令直接充当。
- `K_root` 不写 SQLite、日志、环境变量、命令行或导出清单。
- 每个 workspace 使用随机 DEK；OS vault 只保存 `K_root`，不保存逐条秘密。根密钥轮换只重包裹 SQLite `keysets` 中的 DEK，DEK 轮换才重加密字段。
- Windows 不使用 `CRYPTPROTECT_LOCAL_MACHINE` 保护个人秘密，因为它扩大到本机其他用户。
- 跨平台 vault 返回 locked/unavailable/denied/cancelled 时 fail closed，不回退明文。

Microsoft 说明 `CryptProtectData` 默认与相同用户凭据/机器相关并提供完整性保护；`CRYPTPROTECT_LOCAL_MACHINE` 允许本机任意用户解密，参见 [CryptProtectData](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)。

## 5. 字段加密

推荐 AEAD 为 AES-256-GCM；如果实现选择 XChaCha20-Poly1305，必须明确它不是 RFC 8439 的 IETF ChaCha20-Poly1305 变体。

数据库字段：

```text
ciphertext | nonce | algorithm | key_version | secret_ref | updated_at
```

AAD 至少包含：

```text
app_id | schema_version | workspace_id | config_id | field_path | keyset_id | secret_generation
```

同一 key 下 nonce 不得复用。nonce、salt、DEK、token 都来自系统 CSPRNG；时间戳、自增 ID、UUID v1 或普通 PRNG 不可作为密钥或 nonce 来源。认证失败时不得输出任何可见明文。

## 6. 便携导出加密

含秘密导出采用信封结构：

1. 生成随机 256-bit export DEK。
2. 以 Argon2id 从用户口令和 16-byte 随机 salt 派生 KEK。
3. KEK 用 AEAD 包裹 DEK；DEK 加密 manifest + configs + secrets。
4. header、KDF 参数、算法、版本和 manifest hash 纳入 AAD。
5. 导入前先限制文件大小、Argon2 `m/t/p` 和解压比，再运行 KDF。

默认参数建议从 RFC 9106 的内存受限方案 `m=64 MiB, t=3, p=4` 起步，并在最低支持设备上测量。参数随文件存储，产品下限不可被恶意文件降级。参考 [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106) 与 [RFC 5116](https://www.rfc-editor.org/rfc/rfc5116)。

## 7. 秘密交互原则

- 桌面 UI：默认掩码；设置/替换秘密走专用对话框，不放 Monaco 正文。
- REST：agent-safe API 永不返回明文；秘密设置请求只在可信 Tauri 主窗口中进入待处理队列，不返回会话 URL。
- MCP：tool/resource/prompt/result 中不得出现明文秘密；只返回 `configured`、scope、更新时间和 opaque reference。
- 剪贴板：P0 不提供“复制秘密”；若后续提供，必须短时清理并说明操作系统剪贴板历史风险。
- 日志：禁止记录请求体、配置正文、Authorization、URL query、环境变量 dump。

## 8. REST/MCP 安全

- 默认关闭，只绑定 `127.0.0.1` 和可选 `[::1]`，绝不回退 `0.0.0.0`。
- 每次 HTTP daemon 启动生成至少 256-bit 随机 bearer；持久客户端使用独立、可撤销、带 audience/scope/expiry 的 token，数据库只存摘要。stdio 使用父子进程管道或 OS ACL 本地 IPC grant，不使用 Authorization header 或长期环境变量 bearer。
- `Host` 只接受运行时公布的 IP literal + port；浏览器来源使用精确 Origin allowlist，拒绝 `null` 与反射 Origin。
- 默认无 CORS；确需浏览器客户端时只允许精确方法/header/origin。
- mutation 只接受 JSON、自定义 header 和认证，不允许 GET 改变状态。
- body 大小、超时、并发、速率均设上限；响应 `Cache-Control: no-store`。
- token 只进 Authorization header，不进 URL、日志、审计或 MCP header 扩展。

回环地址不等于身份认证；RFC 8252 也提示本机其他应用可能访问/截获 loopback。参考 [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252) 与 [OWASP REST Security](https://cheatsheetseries.owasp.org/cheatsheets/REST_Security_Cheat_Sheet.html)。

## 9. Tauri 安全

- 仅主窗口获得必要的自定义 config commands；编辑器 webview 不获得 autostart、shell、全盘 fs 或 secret reveal。
- capabilities 显式列出窗口；deny 优先，不使用 wildcard remote origin。
- 自定义命令进入 AppManifest/permission，而非默认对所有 webview 可调用。
- CSP 默认拒绝远程脚本、frame 和 object；Monaco 例外以构建实测为准并保持最小。
- 所有前端 DTO 都是不可信输入，Rust 侧重新校验。

## 10. 轮换与恢复

- 根密钥轮换：写入新 key → 重包裹全部 DEK → 事务提交 key version → 验证当前库及所有保留的本机备份 → 延迟删除旧 key。未能验证的备份必须重新包装或明确作废。
- 任一阶段崩溃后必须至少有一把 key 可完整恢复；不先删旧 key。
- 删除秘密时先落 tombstone；OS vault 清理失败进入可重试队列，不谎报彻底删除。
- 普通数据库备份只包含 secret reference/ciphertext；不宣称包含 OS vault。

## 11. 安全验收清单

- [ ] canary secret 不出现在 SQLite 明文、日志、命令行、错误、普通导出、MCP/REST 响应。
- [ ] 用户 A 保护的数据在用户 B 会话中无法解密。
- [ ] vault 锁定/缺失/拒绝时写入失败且没有明文降级。
- [ ] 密文、nonce、AAD、tag 任意修改都 fail closed。
- [ ] 相同数据和口令连续导出得到不同 salt、DEK、nonce 与密文。
- [ ] 恶意 KDF 参数、超大/压缩炸弹在分配大内存前被拒绝。
- [ ] 无 token、错 token、恶意 Origin、DNS rebinding Host、简单表单 POST 均不能变更状态。
- [ ] 非授权 webview 调用高权限 Tauri 命令被拒绝。
- [ ] 根密钥轮换各阶段崩溃注入可恢复。
- [ ] 安全文档明确记录同用户恶意进程、管理员、调试器、swap/crash dump 为剩余风险。

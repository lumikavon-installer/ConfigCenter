# Requirements: ConfigCenter

**Defined:** 2026-09-07
**Core Value:** 可靠保存、找回和复用配置，秘密明文不进入普通历史或自动化接口。

## v1 Requirements

v1 对应 docs P0；所有需求尚待实现和验证。Windows/单用户/格式等原始假设仅用于当前规划，不升级为已确认事实。

### 基础保存

- [ ] **CORE-01**: 用户可在空间内创建唯一名称的 JSON 配置，并在重启后读到同一对象和正文。
- [ ] **CORE-02**: 用户保存配置时，正文、不可变修订、父修订、内容哈希和脱敏审计在同一事务提交；失败或进程崩溃只保留全部旧状态或全部新状态。
- [ ] **CORE-03**: 用户在两个客户端同时编辑同一配置时，过期 expected revision 在事务内被拒绝，并显示冲突而不覆盖。
- [ ] **CORE-04**: 用户可在真实 Tauri WebView2 中离线使用 Monaco JSON 编辑、错误定位和保存；未授权 webview 无法调用高权限命令。

### 秘密边界

- [ ] **SAFE-01**: 用户可在字段首次持久化前声明秘密并通过独立可信桌面对话框录入；编辑器与不可变历史仅含 SecretRef，历史明文字段提升默认拒绝。
- [ ] **SAFE-02**: 用户的根密钥由 Windows 用户范围 OS vault 保护，workspace DEK 被包裹后存库，秘密采用随机 nonce 与绑定上下文 AAD 的 AEAD。
- [ ] **SAFE-03**: 用户遇到 vault locked/unavailable/denied/cancelled 或密文认证失败时得到明确错误，无明文降级或部分明文输出。
- [ ] **SAFE-04**: 用户在手动锁定、系统锁屏、睡眠或空闲超时后清除解密缓存；非秘密配置仍可查看与编辑。
- [ ] **SAFE-05**: 用户可替换秘密并增加 generation；旧引用不能跨配置解析，正文恢复只指向当前秘密 generation。
- [ ] **SAFE-06**: 用户可执行根密钥轮换，每个崩溃点至少保留一把可恢复 key；保留备份重包裹验证或明确作废后才删除旧 key。
- [ ] **SAFE-07**: 用户的 canary secret 不出现在数据库明文、WAL、日志、错误、命令行、普通导出及 REST/MCP 返回中；普通 UI 不提供 reveal 或复制秘密。

### 配置库

- [ ] **LIB-01**: 用户可管理空间、配置描述、标签和格式，并收到同空间重名的明确错误。
- [ ] **LIB-02**: 用户可全文搜索非秘密正文并按空间、格式、标签、状态筛选，查看收藏及最近使用。
- [ ] **LIB-03**: 用户可归档与取消归档；归档仅隐藏活动列表，不进入回收站。
- [ ] **LIB-04**: 用户可软删除配置并在 10 秒内撤销；对象与修订保持，撤销后仍有 30 天回收站保留期。
- [ ] **LIB-05**: 用户可从回收站恢复；永久清除要求输入配置名，幂等到期清理失败显示 cleanup_pending，可重试且已删除秘密引用不可解析。

### 编辑与历史

- [ ] **EDIT-01**: 用户可编辑 JSON/YAML/TOML/dotenv/plaintext，获得语法高亮、查找替换、行列定位、撤销重做与适用格式的格式化。
- [ ] **EDIT-02**: 用户可给 JSON 绑定不可变 Schema 版本，查看含行、列、规则的诊断，Rust 保存端重新校验。
- [ ] **EDIT-03**: 用户切换配置或被导入覆盖且有未保存修改时，可选择保存、放弃或取消，并保留错误后的草稿。
- [ ] **EDIT-04**: 用户可比较任意两个修订，并将旧版恢复为新修订，保留历史及并发保护。
- [ ] **EDIT-05**: 用户隐藏/显示窗口后编辑器布局正确，100 次循环没有重复 model/listener/worker 泄漏。

### 桌面生命周期

- [ ] **DESK-01**: 用户关闭主窗口后应用常驻托盘，可打开、快速搜索、锁定秘密并通过退出真正终止进程。
- [ ] **DESK-02**: 用户可显式启用默认关闭的开机自启；真实 OS 重启以 --silent 启动，无闪窗或抢焦点，系统手工禁用后准确回读且不擅自恢复。
- [ ] **DESK-03**: 用户普通二次启动唤醒窗口、静默二次启动保持焦点；20 个并发启动仅留下一个权威实例。
- [ ] **DESK-04**: 用户关机或注销时不被未保存弹窗无限阻塞，已提交数据保持一致。

### 导入导出与恢复

- [ ] **PORT-01**: 用户可导入五种配置格式和 ConfigCenter bundle，经选文件、解析预检、冲突预览、确认、提交五步，预检不改变数据库。
- [ ] **PORT-02**: 用户导入的文件在高成本工作前受大小、深度、条目数、压缩比和 KDF 上限约束；重复 key、路径逃逸、链接、reparse point 与 ADS 被拒绝。
- [ ] **PORT-03**: 用户可逐项 skip/rename/replace/merge，合并展示字段 diff；plaintext 不提供合并，dotenv 合并待决前禁用。
- [ ] **PORT-04**: 用户提交导入时重新验证调用者、preview TTL/hash、源文件快照、名称和每项 revision，任何失败全部回滚。
- [ ] **PORT-05**: 用户可导出不含秘密明文、密文或 vault blob 的普通包，包含 manifest、对象 hash、Schema、标签及可选历史。
- [ ] **PORT-06**: 用户仅在可信桌面 UI 经二次确认创建含秘密的便携包，以 Argon2id/随机 DEK/AEAD 加密，不落临时明文。
- [ ] **PORT-07**: 用户可在目标机用口令恢复便携包，并用目标机根密钥重新加密；错口令、篡改、截断与重排失败关闭。
- [ ] **PORT-08**: 用户可创建 SQLite 一致性本机备份；恢复先通过完整性、外键、迁移、业务不变量及全部 DEK/AEAD 验证，再维护停机、排空、关闭连接池并安全替换，失败恢复旧库。

### 本地 REST

- [ ] **REST-01**: 用户显式开启默认关闭的 REST，仅监听 127.0.0.1/可选 ::1，优先 OS 随机端口，端口占用不会回退外网。
- [ ] **REST-02**: 用户为客户端配置独立可撤销的高熵 bearer、scope、audience 和 expiry；数据库只存摘要，严格 Host/Origin，无默认 CORS。
- [ ] **REST-03**: 用户和脚本可通过 docs/04 中全部 P0 配置/空间/Schema/修订端点调用共享用例；列表 cursor/limit 默认 50 上限 200。
- [ ] **REST-04**: 用户的 REST mutation 按操作矩阵携带 If-Match/Idempotency-Key，强 ETag 包含 revision/hash/generation，正确处理 Merge Patch null/数组及幂等冲突。
- [ ] **REST-05**: 用户可通过 REST 预检和确认非秘密导入、普通导出；fileRef 为可信 picker 或受限 spool snapshot，禁止任意路径和含秘密导出。
- [ ] **REST-06**: 用户可通过 REST 创建带版本绑定的秘密待处理请求，桌面完成输入；状态仅 pending/completed/expired/stale，无值或 URL。
- [ ] **REST-07**: 用户可查看经 scope 过滤的 OpenAPI 3.1.2/JSON Schema 2020-12；agent-safe 规范无原始秘密操作和字段。
- [ ] **REST-08**: 用户获得稳定 RFC 9457 错误、no-store 响应、限流/超时/body 上限；无 token、恶意 Host/Origin、超大 body 与旧 ETag 不改变状态。

### MCP 与 Skill

- [ ] **MCP-01**: 用户可启用 configcenter-mcp stdio 子进程，通过用户 ACL grant/受保护通道复用桌面核心；stdout 只有逐行 UTF-8 JSON-RPC，EOF 优雅退出。
- [ ] **MCP-02**: 用户可通过 docs/06 全部 15 个 P0 tools 搜索、读取、校验、创建、修改、状态操作、导入导出及秘密请求；服务端校验输入输出 schema、权限、版本、限流、超时和审计。
- [ ] **MCP-03**: 用户通过四类 resources 与三个 prompts 仅获取脱敏视图，逐次鉴权并拒绝路径穿越，不接收秘密参数。
- [ ] **MCP-04**: 用户的删除、覆盖、导入提交与扩权在执行前有可靠确认；客户端不支持确认时返回 CONFIRMATION_REQUIRED，模型不能代替桌面秘密输入。
- [ ] **MCP-05**: 用户使用的已发布 rmcp SDK 与固定 MCP 协议通过 discover/版本协商、目标客户端 conformance 与兼容矩阵；P1 HTTP 不混入 P0 stdio 验收。
- [ ] **MCP-06**: 编码代理可使用项目级 ConfigCenter Skill，MCP 优先、仅在不可用时回退 agent-safe REST，修改前读版本和校验，冲突停止，无数据库直读、真实凭据或机器路径。

### 设置与交付质量

- [ ] **QUAL-01**: 用户可在设置和健康页查看启动、托盘、编辑器、接口、备份、安全及数据目录的真实 OS/运行时状态，准确呈现 DB busy/vault locked/端口占用/备份失败。
- [ ] **QUAL-02**: 用户的日志与审计仅记录白名单元数据、actor/action/target/result/correlation/source，禁止正文、Authorization、token、环境 dump 和秘密。
- [ ] **QUAL-03**: 用户仅用键盘可完成核心路径，焦点可见，正文对比 >=4.5:1、组件/焦点 >=3:1，状态不只靠颜色，支持 reduced motion 与响应式布局。
- [ ] **QUAL-04**: 用户在 4C/8GB/NVMe Windows 11 参考环境获得冷启动 P95 <=2.5s，10k 配置/100k 修订搜索 P95 <=150ms（30 次），1 MiB 编辑输入 P95 <=50ms/滚动 >=45fps（60 秒并记录 WebView2）。
- [ ] **QUAL-05**: 用户可安装经过签名和真实 Windows/WebView2 验收的离线安装包，升级保留数据，自启注册迁移与卸载清理行为可验证。
- [ ] **QUAL-06**: 维护者可复现锁定依赖与 SQLite 修复版本，所有 IPC/REST/MCP 调用同一应用层且适配器不拼 SQL，OS vault/自启由 port/adapter 隔离。

## Source Traceability

| Category | Source |
|---|---|
| CORE | docs/01 FR-01/03, docs/02 §§3–9 |
| SAFE | docs/01 FR-04, docs/03, docs/08 §6 |
| LIB | docs/01 FR-01/11 |
| EDIT | docs/01 FR-02/03, docs/02 §8, docs/09 |
| DESK | docs/01 FR-06, docs/08 |
| PORT | docs/01 FR-05, docs/07, docs/03 |
| REST | docs/01 FR-07, docs/04 全部 P0 operation 矩阵 |
| MCP | docs/01 FR-08/09, docs/05, docs/06 |
| QUAL | docs/01 FR-10/NFR-01–08, docs/02 §13, docs/quality-checklist |

## v2 Requirements

- **PLAT-01**: macOS/Linux vault、托盘、自启、签名及兼容验收。
- **HTTP-01**: MCP Streamable HTTP，独立 token/scope、固定协议与 legacy 兼容矩阵。
- **SCHEMA-01**: YAML/TOML 等格式的语义 Schema。

## Out of Scope

| Feature | Reason |
|---|---|
| 账号、团队、云同步、公网服务 | PRD P0 明确非目标 |
| 执行配置脚本/表达式，任意 SQL/路径/命令，secret reveal | 安全边界明确排除 |
| 项目文件同步、Git 双向同步、浏览器扩展 | 原始开放问题；当前中心库与显式导出范围外 |
| dotenv 字段合并 | docs/07 表与 README/PRD 冲突；PORT-03 保留决策门槛，未确认前禁用 |

## Acceptance Criteria

每条 v1 要求都需可运行行为证据；数据库/crash/vault/桌面/协议验证按来源文档执行。每阶段交付可独立演示的端到端用户能力，需求只能在实现、验证和提交后标记 Complete。

## Definition of Done

全部 v1 需求通过自动检查及必需真实 OS 验收；安全负向矩阵无高危缺口；性能保存采样证据；签名安装包离线可用、升级/卸载可验证。浏览器原型、静态检查或仅构建成功不能替代这些结果。

## Traceability

全部 53 条 v1 需求各归属恰好一个阶段，53/53 已映射，0 遗漏、0 重复；初始均 Pending。跨阶段约束从首个相关能力起持续执行，只有完整验收通过后标记 Complete。

| Requirement | Phase | Status |
|---|---|---|
| CORE-01 | Phase 1 | Pending |
| CORE-02 | Phase 1 | Pending |
| CORE-03 | Phase 1 | Pending |
| CORE-04 | Phase 1 | Pending |
| DESK-01 | Phase 4 | Pending |
| DESK-02 | Phase 4 | Pending |
| DESK-03 | Phase 4 | Pending |
| DESK-04 | Phase 4 | Pending |
| EDIT-01 | Phase 2 | Pending |
| EDIT-02 | Phase 2 | Pending |
| EDIT-03 | Phase 3 | Pending |
| EDIT-04 | Phase 2 | Pending |
| EDIT-05 | Phase 2 | Pending |
| LIB-01 | Phase 2 | Pending |
| LIB-02 | Phase 2 | Pending |
| LIB-03 | Phase 2 | Pending |
| LIB-04 | Phase 2 | Pending |
| LIB-05 | Phase 2 | Pending |
| MCP-01 | Phase 6 | Pending |
| MCP-02 | Phase 6 | Pending |
| MCP-03 | Phase 6 | Pending |
| MCP-04 | Phase 6 | Pending |
| MCP-05 | Phase 6 | Pending |
| MCP-06 | Phase 6 | Pending |
| PORT-01 | Phase 3 | Pending |
| PORT-02 | Phase 3 | Pending |
| PORT-03 | Phase 3 | Pending |
| PORT-04 | Phase 3 | Pending |
| PORT-05 | Phase 3 | Pending |
| PORT-06 | Phase 3 | Pending |
| PORT-07 | Phase 3 | Pending |
| PORT-08 | Phase 3 | Pending |
| QUAL-01 | Phase 7 | Pending |
| QUAL-02 | Phase 7 | Pending |
| QUAL-03 | Phase 7 | Pending |
| QUAL-04 | Phase 7 | Pending |
| QUAL-05 | Phase 7 | Pending |
| QUAL-06 | Phase 7 | Pending |
| REST-01 | Phase 5 | Pending |
| REST-02 | Phase 5 | Pending |
| REST-03 | Phase 5 | Pending |
| REST-04 | Phase 5 | Pending |
| REST-05 | Phase 5 | Pending |
| REST-06 | Phase 5 | Pending |
| REST-07 | Phase 5 | Pending |
| REST-08 | Phase 5 | Pending |
| SAFE-01 | Phase 1 | Pending |
| SAFE-02 | Phase 1 | Pending |
| SAFE-03 | Phase 1 | Pending |
| SAFE-04 | Phase 2 | Pending |
| SAFE-05 | Phase 2 | Pending |
| SAFE-06 | Phase 3 | Pending |
| SAFE-07 | Phase 7 | Pending |

---
*Last updated: 2026-09-07 after source-based requirements extraction*

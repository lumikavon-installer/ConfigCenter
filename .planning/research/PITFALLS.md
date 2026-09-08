# Pitfalls Research

**Domain:** Windows 本地配置中心、秘密隔离与桌面自动化
**Researched:** 2026-09-07
**Confidence:** MEDIUM

研究基于 `.planning/PROJECT.md`、docs/02、03、06、07、08 设计基线及下列官方来源；阶段名称是路线图建议，不代表已批准的阶段编号。外部资料经过实际抓取，研究 seam 指定的 jina 不可用，回退内置 web 搜索并打开官方页面；`classify-confidence --provider websearch --verified` 返回 MEDIUM。本文的预防方案为基于来源和项目约束的工程判断，尚无产品运行验证。

## Critical Pitfalls

### 1. 第一版先存明文，后续再加秘密功能

**What goes wrong:** 秘密已经进入不可变修订、WAL、索引、备份或错误信息；当前字段改成引用无法撤回旧副本。项目核心价值在首次保存时即被破坏。

**Why it happens:** 将秘密管理当作后续独立功能，允许 Monaco 正文或普通创建 DTO 接受已知秘密字段；误把字符串扫描当作完整秘密识别。

**How to avoid:** 首阶段定义非秘密正文与 `SecretRef` 类型边界、首次持久化前声明和可信录入入口。若完整 vault 尚未完成，首阶段必须拒绝秘密保存；不可先落明文再迁移。校验失败、草稿、诊断、日志都只允许安全字段。已存在普通历史的字段提升默认拒绝并告知外部副本无法自动净化；检测器只作辅助提示。

**Warning signs:** `content: String` 同时承担普通正文与秘密；秘密对话框先把值拼回编辑器；可在保存后才设置秘密标记；搜索索引接收原始请求。

**Phase to address:** 首个保存/重启读取切片；秘密阶段扩展。用 canary 检查主库、WAL、历史、索引、日志、错误及普通导出，失败路径也覆盖。依据：PROJECT 核心价值、docs/03、07。

### 2. “可信对话框”只是同一个 WebView 里的组件

**What goes wrong:** 被攻陷的编辑器 WebView 能调用秘密写入/解锁或系统命令；React modal 不形成 capability 边界。

**Why it happens:** 只配置插件 permission，漏掉自定义命令；给 `main` 赋权时忽略编辑器也在其中。Tauri 默认允许所有应用窗口/WebView 调用已注册的应用命令，多个 capability 的权限会合并。[Tauri capabilities](https://v2.tauri.app/security/capabilities/)

**How to avoid:** 在首个 IPC 命令前建立 AppManifest 命令清单、显式 capability 和授权矩阵。若必须隔离编辑器与秘密录入，使用独立可信 WebView/window 或经验证的原生路径；领域授权依据运行时来源，不接收客户端自报 `trusted=true`。禁止通用 fs/shell、secret reveal；Rust 侧重验所有 DTO。

**Warning signs:** `windows:["*"]`、未列入 AppManifest 的自定义命令、共享 `main` 上同时存在编辑器和高权限对话框；前端隐藏按钮被当作授权。

**Phase to address:** 首阶段架构约束；秘密阶段验证从未授权 WebView 直接 invoke 被拒绝。待研究：选定 Tauri/WebView2 版本的独立窗口边界与焦点体验。

### 3. 导入只有“全成功提示”，没有单一提交点

**What goes wrong:** 预览写主库、逐条 commit、提交时重新读取变化文件，或在事务内逐条写 OS vault，导致半包导入和预览失效后覆盖。

**Why it happens:** 将解析、用户确认、文件系统、vault 与数据库混成一个长事务，默认外部系统也能随 SQLite 回滚。

**How to avoid:** 受限不可变 snapshot → 完整预检 → caller/hash/TTL 绑定 preview → 事务内复核 revision/唯一约束 → 单次 SQLite commit。K_root 在事务前可用；DEK 包裹、秘密密文、修订、标签与审计同库提交。KDF、解压、解析先有预算；不要持写锁等待用户。提交阶段仅接受预检后的计划，禁止再次信任源路径。

**Warning signs:** preview 增加正式配置行；失败结果写“已导入前 7 项”；commit 不检查源 hash 或预期 revision；进程崩溃后残留正式 binding。

**Phase to address:** 导入阶段；磁盘满、vault 拒绝、过期 preview、源替换、并发改名和每条写入点故障注入均验证零部分业务结果。依据：docs/07。SQLite 的跨 ATTACH WAL 事务不提供整体原子性，不能据此拆库。[SQLite WAL](https://sqlite.org/wal.html)

### 4. 备份可打开被误认作秘密可恢复

**What goes wrong:** `integrity_check` 通过但对应根密钥已删除；恢复时连接池仍握住旧文件；直接复制活跃主库遗漏 WAL。

**Why it happens:** 把数据库完整性与密码学可恢复性混同；把本机备份宣传成跨机便携包。DPAPI 默认关联用户凭据与机器，机器范围标志还会扩大可解密用户范围。[Microsoft DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)

**How to avoid:** 在线备份采用一致快照 API；恢复前在候选库验证 schema、外键、业务 hash、全部 wrapped DEK 和 AEAD tag/AAD。进入维护态，停止适配器接单、排空事务、关闭全部连接、保留旧副本后才替换。根密钥轮换采用持久状态机：新 key 可用 → 重包裹提交 → 当前库与保留备份验证 → 延迟清理旧 key。便携包采用独立口令信封，目标机重加密，不复制源 vault blob。[SQLite Backup API](https://sqlite.org/backup.html)

**Warning signs:** “备份成功”仅检查文件存在；旧 key 在库提交前删除；恢复代码直接 rename 当前库；轮换报告不列备份依赖。

**Phase to address:** 密钥层级在首阶段固定；轮换及恢复在备份阶段做每个崩溃点重启演练。依据：docs/03、07、08。

### 5. 锁了 SQLx 版本，却没有核验实际 SQLite

**What goes wrong:** 发布包使用存在 WAL-reset 缺陷的引擎，或者开发/生产链接不同 SQLite；“应用单写入器”被误当作可绕过底层修复的证明。

**Why it happens:** 只检查 Cargo 顶层依赖，不检查 bundled/native 特性、传递依赖和运行时引擎。官方确认 WAL-reset 修复在 3.51.3 及以后，另有部分旧分支回移；3.51.3 发布记录也列出该修复。[WAL 缺陷说明](https://sqlite.org/wal.html#walresetbug)、[3.51.3 发布说明](https://sqlite.org/releaselog/3_51_3.html)

**How to avoid:** 采用 STACK.md 已核验的 SQLx 0.9.0 / libsqlite3-sys 0.37.0 bundled SQLite 3.51.3 路径；发布门禁回读 `sqlite_version()`/source ID、构建特性及每个连接的 WAL/FULL/foreign_keys/busy_timeout。版本安全范围以经验证修复版本为准，不靠字符串比较。保留单写入协调器、短事务与有界 BUSY 重试。

**Warning signs:** 系统 DLL 静默替换 bundled 引擎；测试只用内存库；手工 checkpoint 与写入争用；依赖升级没有安装包运行时回读。

**Phase to address:** 首个数据库持久化阶段，发布阶段复验。修复已被官方证实；项目实际产物尚待验证。

### 6. MCP stdio 子进程变成第二个数据库写入者

**What goes wrong:** 桌面、每个 MCP 宿主各自打开库及 vault，各持有一套锁定/授权状态；数据库恢复和全局退出失去控制。

**Why it happens:** 将“所有适配器复用 Rust crate”误当成“所有请求进入同一个权威运行中实例”。

**How to avoid:** `configcenter-mcp` 只桥接到桌面核心；使用显式用户 DACL、受保护句柄/经验证的 client grant、scope、撤销、过期与请求上限。Windows 默认管道安全描述符包含 Everyone/anonymous 读取权限，不能使用默认值作为安全证明。用户 ACL 也不等于同用户进程的逐客户端授权。[Microsoft Named Pipe Security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)

**Warning signs:** bridge 依赖数据库仓库或自行解密；环境变量里出现长期 bearer；知道管道名即可调用；核心不在时自动另起数据库服务。

**Phase to address:** 自动化接口阶段；先明确 grant 签发、继承、撤销和服务端身份确认，再实现 tools。验收跨用户拒绝、未授权同用户 grant 拒绝、撤销立即生效、核心恢复时停止接单及 stdout 零日志。完全控制当前用户会话仍为项目已声明剩余风险。

### 7. 把工具注解或模型回复当作用户确认

**What goes wrong:** `confirmed:true`、提示词中的“用户已同意”或工具 annotation 即可执行删除/覆盖/导入；确认后参数、revision 已变却继续执行。

**Why it happens:** 协议能表示输入交互，被误认为协议已保证人类确认。MCP 不规定统一 UI，敏感操作确认属于客户端行为建议；服务端仍负责访问控制。[MCP tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

**How to avoid:** 形成明确客户端信任/能力矩阵；可靠确认记录绑定 caller、操作、参数摘要、目标 revision、TTL 与单次使用，事务内复核。无法证明可靠确认时返回 `CONFIRMATION_REQUIRED`，转可信桌面确认。MRTR 是承载机制，不自动增加身份保证。秘密请求只返回 opaque request ID，不提供秘密表单 URL。

**Warning signs:** 可从同一 tool 参数自行制造确认；工具重试重复提交；仅测试最新版宿主；桌面已取消，MCP 仍成功。

**Phase to address:** MCP 阶段专项研究；覆盖取消、超时、参数篡改、重放、旧 revision、断管重启和结果丢失后的重试。rmcp 版本支持不能替代客户端兼容证据。

### 8. 插件 enable 成功被当成静默自启验收

**What goes wrong:** 设置显示已启用但 OS 禁用了启动项；首次启动闪窗；第二个 silent 实例抢焦点；关闭拦截导致托盘退出失败。

**Why it happens:** 只验证布尔设置与浏览器原型。Autostart 提供注册/查询能力和启动参数，业务仍需定义窗口及退出状态机；single-instance 要优先注册。[Autostart](https://v2.tauri.app/plugin/autostart/)、[Single Instance](https://v2.tauri.app/plugin/single-instance/)

**How to avoid:** 默认关闭、初始窗口不可见、普通/silent 启动分支、quitting 标志与真实 OS 状态回读。插件查询结果不得未经验证就宣称涵盖 Windows 系统禁用状态；须在目标机器对照系统设置及实际登录启动。安装包执行重启、升级、卸载与 WebView2 离线测试。

**Warning signs:** 先 show 再 hide；退出复用普通 close；测试全是前端 mock；任务管理器禁用后 UI 仍“启用”。

**Phase to address:** 桌面集成及发布阶段；20 次并发启动、普通/silent 二次启动、关闭到托盘与真实进程退出分别留证。依据：docs/08。

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|---|---|---|---|
| 普通 DTO 复用秘密 DTO | 少写类型 | 任一日志/序列化路径泄密 | 不接受 |
| UI/REST/MCP 各自实现版本检查 | 快速接接口 | 跨入口丢失更新 | 不接受 |
| 暂不支持 dotenv merge | 缩小解析语义 | 后续补实现 | 可接受；README/PRD 与 docs/07 冲突解决前按禁用规划 |
| 内存库或 mock vault 验证 | 快速反馈 | 无掉电/OS 安全存储证据 | 单元层可用，不能作交付证明 |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|---|---|---|
| 秘密 generation 与并发令牌 | 只比正文 revision，遗漏秘密替换 | 统一领域版本策略；确认 MCP expectedRevision 如何覆盖秘密 generation，REST ETag 不可独自拥有规则 |
| YAML/TOML round-trip | 宣称语义合并能保持全部注释与格式 | 保留原文、展示 diff、明确保真限制；重复 key 拒绝策略统一 |
| 外部 Schema/导入路径 | 自动抓取 `$ref` 或允许任意路径 | 本地受控 schema snapshot；picker 签发 fileRef，spool 限额与 no-follow |
| OS vault lock | vault 可解密即视为应用已解锁 | 独立会话锁状态；锁屏/睡眠事件失效缓存并在下一秘密操作复核 |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|---|---|---|---|
| 读取全部历史再搜索 | 内存增长、搜索超时 | 当前正文/元数据索引、分页和查询计划测量 | 项目目标 10k 配置/100k 修订，P95 150ms |
| 每个按键做全量同步解析/diff | 输入阻塞 | worker、取消旧诊断、保存时权威校验 | 1 MiB、60 秒输入/滚动基准 |
| 隐藏窗口不断创建 model/listener | 恢复后重复事件、内存持续增长 | 明确 model 所有权及 dispose，恢复 layout | 100 次 hide/show 与切换 |
| 长读事务和无预算导入 | WAL 膨胀、DB_BUSY | 限制快照生命周期，监控 checkpoint/队列，预检不占写锁 | 以 WAL/延迟实测告警，不虚构配置数阈值 |

## Security Mistakes

| Mistake | Risk | Prevention |
|---|---|---|
| 日志记录完整错误对象/请求 | 内容或密钥进入诊断 | 字段白名单，canary 覆盖失败路径 |
| AEAD 解密成功前输出流 | 篡改包部分明文可见 | tag/AAD 验证完成后才发布数据；nonce/key 管理独立测试 |
| KDF 参数直接执行 | 内存/CPU 耗尽 | 外层大小、m/t/p 先检查；总任务并发预算 |
| loopback 等于可信 | 网页/本地进程越权 | IP literal + Host/Origin + token/scope，默认关闭、无 CORS；遵循 docs/03 |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---|---|---|
| 正文历史恢复暗示秘密回到旧值 | 用户误判恢复结果 | 明示引用仍指向当前 generation，不保留秘密值历史 |
| 普通导出与本机备份都叫备份 | 跨机恢复失败 | 三种模式分别说明内容和密钥依赖 |
| vault 锁定让全部配置不可用 | 非秘密工作被阻塞 | 非秘密读写继续，秘密相关提交明确失败 |
| 关机未保存提示无限等待 | 阻塞系统退出 | 明确 OS 注销/关机策略，区别用户手动关闭 |

## "Looks Done But Isn't" Checklist

- [ ] 保存：首个 canary 从输入到失败/成功/重启完整链路无普通持久化泄露。
- [ ] 权限：未授权 WebView 的直接 invoke 反向测试通过；不是按钮隐藏测试。
- [ ] 导入：所有失败点无部分配置/修订/密文/审计业务提交。
- [ ] 恢复：旧/新根密钥和每份保留备份实际解密成功，连接池关闭证据可查。
- [ ] 数据库：安装包回读 SQLite 修复版本及每连接 PRAGMA；磁盘库崩溃恢复测试通过。
- [ ] MCP：bridge 不写库；ACL/grant/确认重放拒绝；目标宿主协议实测。
- [ ] 桌面：真实 OS 登录静默、自启被系统禁用、卸载清理、20 次并发启动有证据。

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---|---|---|
| 已持久化明文秘密 | HIGH | 停止传播，告知轮换真实凭据，盘点历史/索引/备份/日志；不能承诺抹除外部副本 |
| 半导入 | HIGH | 隔离错误版本，按相关 ID/审计定位；从已验证快照恢复，禁止盲删所有“新数据” |
| 轮换中断 | MEDIUM/HIGH | 读取持久状态，保留旧 key，验证可解密集合，再幂等续跑或回滚 |
| 数据库损坏 | HIGH | 保留原库与 sidecar 证据，停止写入，用经密码学验证的备份恢复；无有效密钥不能承诺找回秘密 |
| 自启状态不一致 | LOW | 以 OS 实际状态更新展示，经显式用户操作才重新注册 |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---|---|---|
| 明文历史污染、WebView 越权、旧 SQLite | 首个安全保存切片 | canary、拒绝路径、AppManifest、真实数据库重启、引擎回读 |
| 版本语义分裂 | 配置版本与搜索 | 同一旧令牌竞争仅一方成功，秘密 generation 变更也检测 |
| 密钥轮换/锁定不完整 | 秘密生命周期 | 篡改与崩溃矩阵、锁屏事件、旧备份依赖 |
| 非原子导入、错误恢复 | 导入导出与备份 | 不可变 preview、事务故障注入、完整恢复演练 |
| 假静默/假退出 | 桌面系统集成 | 登录启动录像/状态、进程/托盘、升级卸载证据 |
| 多写入者、伪确认 | REST/MCP 自动化 | bridge/grant 专项研究，宿主兼容、重放/撤销/越权拒绝 |
| 原型当交付 | 发布验收 | 签名安装包、离线 WebView2、性能和真实 OS vault；签名条件未定则明确未完成 |

## Sources

外部来源均为官方，访问日 2026-09-07；SQLite 修复发布日 2026-03-13；MCP 固定规范日期 2026-07-28。实时文档不替代锁定版本实测。

- [SQLite WAL](https://sqlite.org/wal.html)、[SQLite 3.51.3 release](https://sqlite.org/releaselog/3_51_3.html)、[Backup API](https://sqlite.org/backup.html)。
- [Tauri capabilities](https://v2.tauri.app/security/capabilities/)、[Autostart](https://v2.tauri.app/plugin/autostart/)、[Single Instance](https://v2.tauri.app/plugin/single-instance/)。
- [Microsoft DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)、[Named Pipe Security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)。
- [MCP tools 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)。
- 本地设计基线：[PROJECT](../PROJECT.md)、[架构](../../docs/02-technical-architecture.md)、[安全](../../docs/03-security-design.md)、[MCP](../../docs/06-mcp-design.md)、[导入导出](../../docs/07-import-export.md)、[桌面行为](../../docs/08-desktop-behavior.md)。

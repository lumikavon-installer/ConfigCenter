# ConfigCenter 架构研究

**领域：** Windows 优先、单用户、本地配置与秘密管理桌面应用  
**研究日期：** 2026-09-07  
**工具置信度：** LOW（`classify-confidence --provider webfetch --verified` 的实际返回）；以下区分项目约束、已读取官方依据与待实测建议，不把工具分级提升为生产验证。

## 结论与证据边界

沿用 Rust 六边形架构与 Tauri v2、Monaco、SQLite。一个桌面核心拥有领域状态与数据库写入权，IPC、REST、MCP 只转换协议和建立调用身份。首个切片应让用户完成非秘密配置编辑、提交、退出、重启读取，同时验证秘密预声明与非授权 webview 拒绝访问；不能先做完整 UI、最后再补持久化与秘密边界。

这属于对 `.planning/PROJECT.md`、`docs/02`、`docs/03`、`docs/06`、`docs/08` 的实现建议，不新增云端、跨设备同步、文件监视或独立常驻服务。浏览器原型不能证明 SQLite 耐久、OS vault、IPC 权限或 Windows 生命周期已经实现。

本次直接读取官方页面验证关键机制；未验证锁定依赖的编译、安装包或 SDK conformance。为遵守本子任务仅写 ARCHITECTURE.md 的边界，未写 research-plan 临时输入或共享 research-store 缓存；来源按直接官方抓取记录，不能宣称完成缓存流程。

## 系统总览与进程所有权

```text
不可信输入                               受控桌面输入
Monaco 编辑 webview                       独立秘密对话框
      │ 非秘密 DTO / SecretRef                  │ 专用命令
      └──────────────────┬─────────────────────┘
                         ▼
┌──────────────唯一桌面核心进程──────────────────────────┐
│ Tauri IPC   默认关闭的回环 REST   ACL 本地桥接入口      │
│       └───────────────┬──────────────────┘            │
│                       ▼                              │
│ 应用用例：身份/范围/版本/确认/维护态/事务/脱敏审计     │
│                       ▼                              │
│ 领域：Config、Revision、SecretRef、授权与导入计划      │
│             ┌─────────┼───────────┐                  │
│       SQLite 单写入器  Vault/Crypto 受限文件 IO        │
│       并发读连接      OS 根密钥    用户选择的文件      │
└──────────────────────────────────────────────────────┘
                         ▲ 用户 ACL + client grant
独立 configcenter-mcp 桥进程 ──┘
           ▲ stdin/stdout JSON-RPC
       MCP 宿主进程
```

Tauri 主线程拥有窗口、托盘及生命周期；异步运行时承载短用例与接口；CPU 密集解析/KDF 使用有界工作池。MCP 宿主启动的桥进程不打开生产数据库，不持有根密钥，不自行实现 UpdateConfig。桌面核心不可用时有界连接尝试后返回不可用；不得启动一个旁路数据库后端。

| 组件 | 拥有的职责 | 边界与禁止事项 |
|---|---|---|
| 编辑器 UI | Monaco model、dirty 状态、布局、诊断展示 | 正文仍视为不可信；只接收非秘密视图，不持有秘密值 |
| 专用秘密对话框 | 可信录入、一次性提交结果、取消 | 独立 window/webview label；不加载 Monaco、导入文本或远程内容 |
| Tauri IPC | 从实际调用上下文建立窗口身份并映射 DTO | 不信任请求正文自报 actor/window；无通用 fs/shell 命令 |
| Application | 统一授权、确认、事务编排、错误映射 | 三种适配器共享同一用例；不由 UI 决定最终版本有效性 |
| Domain | 唯一名称、不可变修订、状态转换、SecretRef 不变量 | 无 SQLx/Tauri/Axum 依赖，普通领域 DTO 不含 SecretString |
| SQLite adapter | migrations、读连接、写入协调、查询、审计持久化 | 一次事务提交相关业务状态；不把进程内锁当唯一数据库一致性机制 |
| Vault/Crypto adapter | OS 根密钥、DEK 包裹、AEAD、锁定缓存 | 密钥不进配置 DTO、日志和数据库根密钥字段 |
| Import/Export | 有界预检、不可变计划、用户选择路径与导出 | 文件系统不是导入的第二提交点 |
| REST adapter | 回环 listener、token/scope、Host/Origin、限流 | 默认关闭；请求不能携带秘密明文调用普通更新 |
| MCP bridge | stdio framing、协议版本映射、本地桥通信 | stdout 只有协议；无 SQLite 或解密；断线不虚构原请求结果 |
| Desktop lifecycle | 单实例、静默启动、托盘、锁屏与维护态 | OS 自启状态回读；退出和隐藏分离 |

## 建议目录与依赖方向

```text
src/
├── features/configs/       # 列表、编辑、版本 UI
├── editor/                 # Monaco 本地 worker/model 管理
├── secret-dialog/          # 独立入口及最小依赖
└── shared/ipc/             # 非秘密类型与稳定错误映射
src-tauri/
├── capabilities/           # 按 label 显式权限
├── permissions/            # 自定义命令权限
├── migrations/
└── src/
    ├── domain/             # 配置、修订、策略、导入计划
    ├── application/        # 用例及 repository/vault/file ports
    ├── infrastructure/     # sqlite、vault、crypto、filesystem
    ├── adapters/           # tauri_ipc、rest、mcp_bridge
    ├── desktop/            # 启动、托盘、维护态、退出
    └── bin/configcenter-mcp.rs
```

先用一个 Rust package 内模块表达边界；没有独立版本或构建需求时不拆许多 crates。桥 binary 只依赖共享协议类型及传输代码，避免顺手复用会打开数据库的完整启动函数。具体路径是建议，沿用 docs/02 模块语义即可。

## 核心架构模式

### 1. 分窗授权与秘密专用命令

Tauri 官方说明多个 capability 的权限会合并，注册的应用自定义命令默认可被所有 webview 调用，需要使用 AppManifest::commands 纳入权限控制。[Tauri Capabilities](https://v2.tauri.app/security/capabilities/)

由此建议：秘密对话框必须具有独立、受 Rust 控制的 label；编辑器不能创建任意窗口或自行加载该入口。`SubmitSecret` 只向专用 label 授权，并在 Rust 复核请求 ID、目标字段、版本、过期时间与 vault 状态。普通 React modal 与 Monaco 共用 JS 上下文，不满足这里的隔离目的。分窗仍依赖最小 capability、受控内容及核心校验，不能宣称抵抗完全控制当前用户会话的进程。

秘密请求绑定 config/field/expected version，完成后普通窗口和 agent 只收到 configured/status/reference。秘密输入不进入共享 Zustand、Query cache、事件总线、Monaco undo、浏览器存储或日志。首次秘密持久化先声明再录入；已作为普通明文保存的历史字段默认拒绝提升，以免制造“已加密所以历史也安全”的错误结论。

### 2. 事务内 CAS 与单写入协调

WAL 支持读写并发，但同一时刻只有一个 writer；长读事务还会拖延 checkpoint。采用单写入队列与短事务，读连接有界、及时释放；不要用增加写连接来扩容。[SQLite WAL](https://sqlite.org/wal.html)

应用先做有界语法/业务校验，再进入写协调器，事务内复读当前 revision/secret generation，核验期望版本，插入不可变修订、更新当前指针及审计，一起提交。预检阶段读到的版本不是最终判据。若秘密加密在事务外准备，事务内仍须重验 key version、binding generation 与锁定 epoch，避免轮换或锁定期间提交旧状态。

按项目基线设置并回读 WAL/FULL/foreign_keys/busy_timeout；保存成功只在提交完成后返回。CPU 工作、用户确认和 OS 对话框不得持有写事务。普通更新接口保持 expectedRevision 的领域语义；REST ETag 纳入秘密 generation，须在接口阶段解决正文未变而秘密被替换时的统一冲突判定，不能仅比较 revision ID 就绕过秘密并发。

### 3. 桌面核心与 stdio 的 ACL 桥接

固定 2026-07-28 stdio 官方页面可访问：消息由换行分隔，stdout 仅协议，stdin EOF 是优雅退出信号；请求元数据在消息体内，不存在 HTTP header 层。这只证明规范存在，尚不证明某个 rmcp 发布版本实现了 discover、现代元数据和 MRTR。[MCP stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)

Windows 桥接使用显式 security descriptor；默认 named pipe ACL 包含过宽读取权限，不能照搬。Microsoft 还提示宽泛 FILE_GENERIC_WRITE 会间接包含创建 pipe instance 权限，需选择具体访问权；可用 logon SID 限定登录会话。[Named Pipe Security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)

ACL 解决 OS 用户/会话范围，client grant 解决 ConfigCenter 的客户端 scope、撤销和确认，二者不可互相代替。桥端不能以“同用户进程”自动取得所有 scope。命名冲突、服务端身份、grant 绑定及撤销中的在途请求都列为接口阶段的 Windows 验证任务；不使用长期环境变量 bearer，也不以静默开启 REST 代替桥接。

### 4. 可恢复状态机覆盖数据库外部资源

SQLite 事务无法同时提交 OS vault 与文件替换。根密钥轮换、备份恢复使用显式可恢复状态机，持久记录无秘密的操作阶段和可用旧/新版本，启动时先恢复再接单。根密钥按用户范围保护；Microsoft 文档确认机器范围 DPAPI 会扩大到本机其他用户，不适合此项目个人秘密模型。[CryptProtectData](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)

## 数据流与状态管理

1. **安全保存与重启读取：** Monaco 非秘密草稿 → IPC 验证 → UpdateConfig → 事务内 CAS/修订/审计 → commit → 返回 revision/ETag → UI 标为已保存。退出再启动后从 SQLite 重建列表和内容，不以 localStorage 充当权威记录。未保存草稿默认只在内存；未来若做崩溃草稿恢复，需要独立秘密策略，不暗中引入正文落盘。
2. **秘密录入：** 预声明 SecretRef → 核心创建受限请求 → 专用对话框录入 → vault 解锁/密钥准备 → AEAD → 事务内校验并写密文/generation → 清理临时明文 → 返回状态。vault 不可用时允许无秘密操作继续，秘密写入失败关闭。
3. **历史恢复：** 读取非秘密历史 → 展示 diff → 用户确认 → 以当前版本 CAS 新增修订。秘密引用继续指向当前绑定；不恢复历史秘密值。
4. **导入：** 用户选文件 → 有界解析/冲突预检 → 生成 preview 与摘要 → 确认 → 再核验版本/输入身份 → 单事务写正文、密文、元数据、审计。预检不修改生产数据；取消或提交失败不得留下部分配置。
5. **本机备份：** 使用 Online Backup API 或 VACUUM INTO 得到一致 SQLite 文件。备份含密文不等于同时备份 OS 根密钥，必须记录可恢复性并验证所需 key version。[SQLite Backup API](https://sqlite.org/backup.html)

UI 状态分两类：选中项、面板与 dirty buffer 属于本地交互状态；列表、revision、schema 属于服务器快照。提交后更新或失效对应查询；冲突时保留用户草稿并读取当前版本，禁止自动覆盖。秘密值不属于任何普通缓存类别。Monaco worker 本地打包方案参照官方 ESM 集成，但以锁定版本安装包验证离线与 CSP 为准。[Monaco ESM](https://github.com/microsoft/monaco-editor/blob/main/docs/integrate-esm.md)

## 崩溃与维护态

| 中断点 | 恢复规则 | 必须获得的证据 |
|---|---|---|
| 保存事务提交前 | 全部回滚；已保存版本仍可读取 | 强制终止后无半条修订/孤立当前指针 |
| commit 后响应前 | 结果可能已提交；先查当前状态，不能盲目重放非幂等操作 | UI/agent 可识别不确定结果，CAS 不覆盖新版本 |
| OS 新根密钥写入后、DEK 迁移前 | 保留旧根密钥与旧映射；按记录继续或清理孤立新 key | 每个注入点至少一条完整解密路径 |
| DEK 重包裹事务后 | 使用新映射，保留旧 key 直到保留备份验证完毕 | 当前库及保留本机备份可恢复 |
| 恢复临时库检查失败 | 当前库不变，不进入替换 | integrity/foreign key/业务/AEAD 失败均拒绝 |
| 关闭连接池后、替换中断 | 启动进入恢复流程，依据阶段与候选文件验证选择，不盲目删除 | 真实 Windows 文件替换及 WAL/SHM 场景测试 |
| MCP 桥断开或核心维护 | 停止接单、丢弃未授权待处理状态、明确不可用 | 不产生第二 writer；不自动重放确认性操作 |

数据库恢复顺序沿用项目约束：临时库完整性、迁移、业务及全部密码学恢复性验证 → 维护态拒绝新用例 → 停止接口 → 排空事务 → 关闭整个连接池 → 同目录平台安全替换并保留旧副本 → 重新打开回读 → 成功才恢复接单。维护态必须在应用入口统一判断，不能仅关闭 REST 而仍让 IPC 写入。

单实例须在打开数据库前取得权威实例身份。Tauri 官方要求插件最先注册；普通二次启动与 `--silent` 回调分别处理，参数重新验证。[Tauri Single Instance](https://v2.tauri.app/plugin/single-instance/)

## 构建顺序与路线图依赖

| 顺序 | 可运行纵向切片 | 为什么现在做 | 验证出口 |
|---|---|---|---|
| 1 | 一个空间/配置的安全保存、退出、重启读取；SecretRef 预声明与专用录入最小路径 | 提前打通 WebView/IPC/SQLite/OS vault，不让明文历史成为默认模型 | 真实 Windows 读取一致、canary 不泄漏、vault 失败关闭、错误 label 被拒绝 |
| 2 | 五格式编辑、诊断、版本 diff/恢复、并发冲突、列表组织 | 以真实领域模型扩展编辑与管理能力 | 冲突保留草稿、恢复产生新修订、锁定不阻塞无秘密编辑 |
| 3 | 完整秘密锁定与轮换、导入预检/事务、便携导出/本机恢复 | 依赖已稳定引用、版本与事务边界 | 轮换与恢复逐阶段崩溃注入、导入无部分提交 |
| 4 | REST 与 MCP stdio、grant/确认/撤销、共享契约 | 重用已验证用例，补齐本地协议边界 | rmcp 版本矩阵、stdout、ACL、scope、秘密输出 canary |
| 5 | 完整托盘/静默自启、安装升级、性能/可访问性验收 | 系统行为与交付收口；启动/退出基本能力已在首切片存在 | 真机安装包、OS 回读、离线与 WebView2 验证 |

这些是切片依赖建议，不把秘密安全、基础生命周期或故障处理整体拖到后期。首切片可先支持一种格式打通路径，其余四种在后续补齐 P0；对外不能标为 P0 已完成。秘密窗口隔离、轮换恢复、named pipe 身份/grant、MCP SDK 兼容均需阶段专门研究；标准 CRUD 与列表组件无需重复广泛选型。

## 容量与性能

规模按单设备配置/修订数衡量，不按 SaaS 用户数。保持单体桌面核心，避免引入队列服务、分布式事务或微服务。

| 负载 | 先观察什么 | 达不到目标时的局部调整 |
|---|---|---|
| 10k 配置 / 100k 修订 | 查询计划、扫描行数、正文物化、IPC 响应大小 | 索引与分页、摘要 projection、有界搜索；不一次加载全部历史 |
| 1 MiB 编辑 60 秒 | 输入延迟、诊断频率、worker 与 model 生命周期 | 去抖校验、取消旧诊断、减少正文跨 IPC 往返 |
| 连续保存与导入 | writer 排队、FULL commit、checkpoint 延迟 | 缩短写事务、把解析移出事务、有界 busy 重试 |
| 备份与历史浏览同时进行 | 长读事务和 WAL 增长 | 有界读生命周期、备份进度/取消和受控 checkpoint |

PROJECT.md 的启动、搜索和编辑 P95 目标仍未实测。锁定依赖时另查 SQLite WAL 页的 WAL-reset 修复说明与实际链接版本，不能只凭 ORM 版本推断安全性。

## 应避免的结构

- **三套保存逻辑：** IPC、REST、MCP 各自实现 SQL/审计会产生不同并发规则；统一进入应用用例。
- **把同一个页面的弹窗叫可信秘密界面：** 无法隔离编辑器 JS；使用独立受控 label 与专用命令。
- **把 ACL 等同于客户端授权：** 同用户进程仍需应用 grant/scope；不把 named pipe 名称当凭据。
- **把轮换写成单个跨存储事务：** OS vault 不参与 SQLite 回滚；采用可恢复阶段并延迟删除旧 key。
- **复制活跃 db 主文件或替换已打开文件：** 忽略 WAL/连接状态；采用 SQLite 快照与维护态替换。
- **在未确认 SDK 支持时宣布 MCP conformance：** 规范页面与 SDK 发布是两份证据，必须分别验证。

## 来源与未决问题

项目权威输入：`.planning/PROJECT.md`、`docs/02-technical-architecture.md`、`docs/03-security-design.md`、`docs/06-mcp-design.md`、`docs/08-desktop-behavior.md`。官方链接随对应事实内联列出，均于 2026-09-07 访问。Tauri capabilities 页面标注 2026-09-03 更新；Microsoft named pipe 页标注 2021-01-07，是稳定 Win32 API 资料；MCP 使用明确 2026-07-28 版本路径；其他滚动文档不虚构发布日期。

仍待关闭：专用秘密窗口与 WebView2 的实际权限验证；OS vault 解锁/锁屏语义；预期修订和秘密 generation 的跨接口一致性；Windows pipe 防冒充与 grant 绑定细节；Windows 文件替换故障恢复；rmcp 发布版本和目标客户端现代协议支持；dotenv merge 的原文冲突。研究建议须经阶段实测，不等于实现已通过。

# Roadmap: ConfigCenter

## Overview

v1.0 MVP 保留全部 53 条 P0 需求：先交付真实 Windows/Tauri 上安全保存并重启读取 JSON 的最小闭环，再完成配置库、恢复、桌面常驻和受控自动化，最后验收可安装发行物。MVP 指逐阶段最小可验证交付，不代表删减 P0 或降低安全、可靠性门槛。Windows 10/11、单设备单用户、应用 ID、五种格式及本机脚本客户端继续作为未确认的规划假设；P1 平台、HTTP transport 和非 JSON 语义 Schema 留在 v2。

配置为 coarse；采用 7 阶段，超出通常 3–5 的压缩目标。研究建议的秘密会话阶段并入配置库，轮换并入恢复；继续合并将把 Windows 恢复实验、系统生命周期、REST 权限矩阵、MCP 客户端确认和签名发布挤入同一验收单元。保留这些自然边界，同时将 Phase 1 限制为 7 条完整需求和 4 份已通过独立审查的可执行计划。

## Phases

**Phase Numbering:** 整数为计划阶段；小数仅供后续紧急插入。采用 sequential，按 1 → 2 → 3 → 4 → 5 → 6 → 7 执行。

- [x] **Phase 1: 安全保存与重启读取** - 离线 JSON、独立秘密录入、原子修订及冲突保护。 (completed 2026-09-09)
- [ ] **Phase 2: 日常配置库与编辑历史** - 五格式、组织检索、回收站、修订恢复与秘密会话。
- [ ] **Phase 3: 可恢复的数据与密钥迁移** - 预检导入、两类导出、本机恢复和可恢复轮换。
- [ ] **Phase 4: Windows 桌面常驻与健康状态** - 托盘、静默自启、单实例和真实状态回读。
- [ ] **Phase 5: 受控本地 REST** - 默认关闭的回环 API、授权、版本与 agent-safe OpenAPI。
- [ ] **Phase 6: MCP stdio 与项目 Skill** - 复用桌面核心的代理工具、脱敏上下文与可靠确认。
- [ ] **Phase 7: Windows 可安装交付** - 全出口安全证据、键盘性能和签名离线安装升级验收。

## Phase Details

### Phase 1: 安全保存与重启读取

**Goal**: 用户可在真实 Windows 桌面离线编辑 JSON，安全保存含秘密引用的配置，退出重启后可靠读取且不会覆盖并发更新。
**Mode:** mvp
**Depends on**: Nothing (first phase)
**Requirements**: CORE-01, CORE-02, CORE-03, CORE-04, SAFE-01, SAFE-02, SAFE-03
**Success Criteria** (what must be TRUE):

  1. 用户在真实 Tauri WebView2 中断网编辑 JSON，使用本地 Monaco 错误定位，在空间内创建唯一名称配置并保存，退出重启后读到同一对象及正文。
  2. 用户首次保存前可声明秘密，经独立可信桌面对话框录入；普通编辑器和所有修订仅有 SecretRef，历史明文字段提升被默认拒绝，未授权窗口调用高权限命令被拒绝。
  3. Windows 用户范围 OS vault 保护根密钥，数据库只保存包裹的空间 DEK 和随机 nonce、上下文 AAD 绑定的 AEAD 密文；用户遇到 locked/unavailable/denied/cancelled 或认证失败时得到明确错误，无明文降级和部分明文结果。
  4. 用户保存成功时正文、不可变修订、父修订、hash 和脱敏审计一致；故障注入及进程崩溃重启后只能观察到全部旧状态或全部新状态。
  5. 两个客户端基于同一修订修改时仅有效提交成功，过期 expected revision 在事务内被拒绝并显示冲突，已提交正文不被覆盖。

**Plans**: 4 executable plans（11 tasks，4 sequential waves；实施、自动证据和真实人工验收均已完成）
**UI hint**: yes

Plans:
**Wave 1**

- [x] 01-01-PLAN.md: 真实 UI→IPC→文件 SQLite 保存/读取/重启 tracer，以及离线 JSON 与工作台状态。

**Wave 2** *(blocked on Wave 1 completion)*

- [x] 01-02-PLAN.md: 每次接受保存的新修订、事务并发拒绝、草稿恢复与崩溃原子性。

**Wave 3** *(blocked on Wave 2 completion)*

- [x] 01-03-PLAN.md: 独立可信窗口秘密录入、原生 vault/AEAD、历史提升拒绝及失败关闭。

**Wave 4** *(blocked on Wave 3 completion)*

- [x] 01-04-PLAN.md: 原生权限/秘密出口证据、真实离线 Windows 与跨用户 vault 验收（自动与人工部分均完成）。

**Scope boundary**: 只完成 JSON 与最小空间/配置选择、保存、错误/冲突反馈；不提前承担完整配置库、五格式、diff、轮换、导入或代理端点。单实例所有权和真正退出只建立核心骨架，完整 DESK 验收归 Phase 4。SAFE-07、QUAL-02、QUAL-06 从本阶段起约束每个实现与负向检查，跨全部入口/出口的完整需求验收归 Phase 7，不在本阶段标记部分 Complete。
**Planning gates**: 明确 Windows vault 后端及可信窗口权限；锁定可解析构建的工具链和依赖，真实连接回读 SQLite 引擎/编译信息及 WAL/FULL/foreign_keys/busy_timeout；在真实 WebView2/CSP 下检验本地 workers。保存成功不能由内存库、浏览器原型或仅构建替代。

### Phase 2: 日常配置库与编辑历史

**Goal**: 用户可组织、检索和编辑日常配置，找回误删或旧版本，并在秘密锁定及更新时保持引用隔离。
**Mode:** mvp
**Depends on**: Phase 1
**Requirements**: LIB-01, LIB-02, LIB-03, LIB-04, LIB-05, EDIT-01, EDIT-02, EDIT-04, EDIT-05, SAFE-04, SAFE-05
**Success Criteria** (what must be TRUE):

  1. 用户管理空间、名称、描述、标签和格式，看到同空间重名错误；按非秘密正文搜索并组合空间/格式/标签/状态筛选，使用收藏与最近列表。
  2. 用户归档/取消归档时不进入回收站，软删除可在 10 秒内撤销并保留对象、修订及规定的 30 天保留期；可恢复、输入配置名永久清除，看到失败 cleanup_pending 并重试，到期清理幂等且删除的秘密引用失效。
  3. 用户在五种格式获得高亮、查找替换、行列定位、撤销重做和适用格式的格式化；JSON 可绑定不可变 Schema 版本并看到行/列/规则诊断，绕过前端的无效保存仍被 Rust 拒绝。
  4. 用户切换配置或外部覆盖前对未保存修改选择保存/放弃/取消，错误后草稿仍在；比较任意两版并恢复为新修订，保留历史和并发保护；窗口隐藏/显示 100 次后布局正确且无重复 model/listener/worker 泄漏。
  5. 用户手动锁定、锁屏、睡眠或空闲超时后解密缓存清除，非秘密配置仍可编辑；替换秘密增加 generation，引用不能跨配置解析，正文恢复仅关联当前 generation。

**Plans**: TBD
**UI hint**: yes

**Planning gates**: 固定编辑 Schema 方言与离线引用策略；在允许秘密替换前明确领域 revision/generation 并发 token，保证后续 REST ETag 和 MCP expectedRevision 等价覆盖秘密变化。使用真实 Windows 锁屏/睡眠事件验证缓存清除。此阶段先落实切换与外部覆盖的草稿保护，EDIT-03 在 Phase 3 具备真实导入入口后完整验收，不提前标记 Complete。

### Phase 3: 可恢复的数据与密钥迁移

**Goal**: 用户可预览后原子导入、选择合适的导出/备份方式，并在错误或中断后恢复数据和秘密访问能力。
**Mode:** mvp
**Depends on**: Phase 2
**Requirements**: PORT-01, PORT-02, PORT-03, PORT-04, PORT-05, PORT-06, PORT-07, PORT-08, SAFE-06, EDIT-03
**Success Criteria** (what must be TRUE):

  1. 用户通过选文件、解析预检、冲突预览、确认、提交五步导入五格式和 bundle；预检不改数据库，在高成本工作前拒绝超预算文件/KDF、重复 key、路径逃逸、链接、reparse point 和 ADS。
  2. 用户逐项选择 skip/rename/replace/merge 并看到字段 diff；plaintext 无 merge，dotenv 未决前禁用 merge。提交重新验证调用者、preview TTL/hash、源快照、名称与各项 revision，任一失败全部回滚；切换配置或被导入覆盖时，未保存修改可保存/放弃/取消且错误后草稿保留。
  3. 用户普通导出得到 manifest、对象 hash、Schema、标签及可选历史，不含秘密明文/密文/vault blob；仅可信桌面经二次确认可生成 Argon2id、随机 DEK 和 AEAD 保护的便携包且不落临时明文。
  4. 用户在目标机用口令恢复便携包并以目标根密钥重新加密；错口令、篡改、截断、重排均失败关闭。本机一致快照须通过完整性、外键、迁移、业务及全部 DEK/AEAD 验证后才维护停机、排空、关闭连接池和替换，失败恢复旧库。
  5. 用户轮换根密钥期间任一崩溃点至少有一把可恢复 key；全部保留备份重包裹验证通过或用户明确作废之后才删除旧 key，重启可完成或安全恢复轮换。

**Plans**: TBD
**UI hint**: yes

**Planning gates**: 解决 docs/07 与 README/PRD 的 dotenv merge 冲突，禁用仅是待决策略；固定格式保真边界、AEAD/KDF 预算、备份 inventory 与旧 key 依赖。Windows 文件替换/磁盘满/崩溃恢复须真机实验，SQLite 是导入唯一提交点；轮换与真实备份联合验收。

### Phase 4: Windows 桌面常驻与健康状态

**Goal**: 用户可让应用可靠常驻并按真实 OS 状态控制启动、锁定和退出，在故障发生时看到可理解的健康状态。
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: DESK-01, DESK-02, DESK-03, DESK-04
**Success Criteria** (what must be TRUE):

  1. 用户关闭窗口后应用留在托盘，可打开、快速搜索和锁定秘密；选择退出后进程真正终止。
  2. 自启默认关闭，用户显式启用后真实 OS 重启以 --silent 启动，无闪窗/抢焦点；用户在系统禁用后设置准确回读且不擅自重建注册。
  3. 普通二次启动唤醒窗口，静默二次启动不改变焦点；20 个并发启动只保留一个权威实例。
  4. 用户关机/注销不被未保存弹窗无限阻塞，重启后已提交数据一致。

**Plans**: TBD
**UI hint**: yes

**Planning gates**: 明确 Windows 系统自启禁用语义和维护态入口；真实登录、锁屏、并发启动和关机验收。先建立设置/健康页真实状态展示，Phase 5/6 引入接口后扩展运行态；QUAL-01 归 Phase 7 完整验收。

### Phase 5: 受控本地 REST

**Goal**: 用户可授权本机脚本调用完整 P0 配置能力，秘密操作只产生待桌面处理的请求，越权或过期写入不改变数据。
**Mode:** mvp
**Depends on**: Phase 4
**Requirements**: REST-01, REST-02, REST-03, REST-04, REST-05, REST-06, REST-07, REST-08
**Success Criteria** (what must be TRUE):

  1. REST 默认关闭；用户显式开启后仅监听 IP 字面量回环 127.0.0.1/可选 ::1，优先 OS 随机端口，占用不回退外网；独立 bearer 可撤销并按 scope/audience/expiry 限权，库中仅存摘要，严格校验 Host/Origin 且无默认 CORS。
  2. 脚本可使用 docs/04 全部 P0 空间/配置/Schema/修订端点和 cursor 分页（默认 50、上限 200）；操作矩阵的 If-Match/Idempotency-Key、强 ETag revision/hash/generation、Merge Patch null/数组和幂等冲突符合契约。
  3. 脚本可用可信 picker 或受限 spool snapshot 的 fileRef 预检/确认非秘密导入和普通导出；任意路径与含秘密导出被拒绝。
  4. 脚本只能创建版本绑定的秘密请求，由可信桌面完成录入；返回仅 pending/completed/expired/stale 状态，不含值或 URL，过期版本不能提交秘密替换。
  5. 客户端得到 scope 过滤的 OpenAPI 3.1.2/JSON Schema 2020-12 和 agent-safe 规范，RFC 9457 错误/no-store/限流/超时/body 上限稳定；无 token、恶意 Host/Origin、超大 body 和旧 ETag 均不改变状态。

**Plans**: TBD
**UI hint**: yes

**Planning gates**: 冻结完整 P0 operation 覆盖表、mutation 幂等范围、版本 token 与秘密请求状态转换；依据 Phase 2 的 generation 语义做跨入口竞争实验。默认关闭、token 配置和可信秘密请求有桌面 UI。

### Phase 6: MCP stdio 与项目 Skill

**Goal**: 用户可让编码代理通过受授权的 MCP/Skill 复用配置，危险操作要求可靠确认，秘密输入始终留在桌面。
**Mode:** mvp
**Depends on**: Phase 5
**Requirements**: MCP-01, MCP-02, MCP-03, MCP-04, MCP-05, MCP-06
**Success Criteria** (what must be TRUE):

  1. 用户启用 configcenter-mcp stdio 后，经用户 ACL grant/受保护通道连接唯一桌面核心；stdout 只有逐行 UTF-8 JSON-RPC，EOF 优雅退出，无第二数据库写入者。
  2. 用户能调用 docs/06 全部 15 个 P0 tools，并获得输入/输出 schema、权限、版本、限流、超时和审计校验；四类 resources 与三个 prompts 逐次鉴权，仅含脱敏视图并拒绝路径穿越及秘密参数。
  3. 删除、覆盖、导入提交和扩权执行前有可靠确认；客户端不能确认时返回 CONFIRMATION_REQUIRED，模型不能代替桌面秘密输入。
  4. 固定 rmcp SDK 与 MCP 协议经过 discover、版本协商、目标客户端 conformance 和兼容矩阵；P0 stdio 不依靠 P1 HTTP 完成验收。
  5. 编码代理可用项目 Skill 优先 MCP，仅不可用时回退 agent-safe REST；修改前读版本并校验，冲突停止，不含真实凭据/机器路径或数据库直读。

**Plans**: TBD
**UI hint**: yes

**Planning gates**: SUMMARY 记录已发布 rmcp 3.2.0 对 2026-07-28 的支持证据，不能替代目标宿主兼容性；固定客户端名单/版本、可靠确认绑定与通道防冒充方案。MCP 复用应用层，并不要求开启 REST 监听。

### Phase 7: Windows 可安装交付

**Goal**: 用户可安装并持续使用经过真实 Windows 验证的离线发行版，所有入口都保持秘密、审计和领域规则边界。
**Mode:** mvp
**Depends on**: Phase 6
**Requirements**: SAFE-07, QUAL-01, QUAL-02, QUAL-03, QUAL-04, QUAL-05, QUAL-06
**Success Criteria** (what must be TRUE):

  1. 用户的 canary secret 在成功、拒绝和故障路径均不出现在数据库明文/WAL/日志/错误/命令行/普通导出/REST/MCP；普通 UI 无 reveal/复制秘密；日志审计只有白名单 actor/action/target/result/correlation/source 等元数据，无正文、Authorization、token 或环境 dump。
  2. 用户仅用键盘可完成核心路径，焦点可见；正文对比 >=4.5:1、组件/焦点 >=3:1，状态不只靠颜色，支持 reduced motion 和响应式布局。
  3. 用户在 4C/8GB/NVMe Windows 11 获得冷启动 P95 <=2.5s；10k 配置/100k 修订搜索 30 次 P95 <=150ms；1 MiB 编辑 60 秒输入 P95 <=50ms/滚动 >=45fps，保存采样和 WebView2 版本证据。
  4. 用户安装经过签名的离线包，在真实 Windows/WebView2 中运行；升级保留数据，自启注册迁移与卸载清理行为符合明确策略且可复验。设置/健康页回读启动、托盘、编辑器、接口、备份、安全和数据目录的真实 OS/运行时状态，准确呈现 DB busy/vault locked/端口占用/备份失败。
  5. 维护者可用锁定依赖复现构建并确认实际 SQLite 修复引擎；同一操作经 IPC/REST/MCP 得到一致应用层规则和拒绝结果，适配器不拼 SQL，OS vault/自启由 port/adapter 隔离。

**Plans**: TBD
**UI hint**: yes

**Planning gates**: 签名渠道/证书、应用 ID、支持 Windows 版本、离线 WebView2 交付和卸载保留数据策略须在发布承诺前关闭；缺证书可继续准备安装与验证材料，但 QUAL-05 保持 Pending。这里是全 53 项整体验收，前阶段已经完成的需求只回归、不重复主归属。

## Cross-Cutting Acceptance

SAFE-07、QUAL-02、QUAL-06 是从 Phase 1 起持续执行的实现约束，在 Phase 7 集齐所有接口/出口证据后才能标记 Complete。EDIT-03 的切换保护在 Phase 2 实现，Phase 3 导入落地后完整验收；QUAL-01 从 Phase 4 起逐步补齐，Phase 7 按全部真实接口状态完整验收。不可把未来才出现的路径标为已通过。

每阶段保留运行证据、失败关闭与故障恢复实验；只有需求完整行为已实现并通过验证才更新为 Complete。全部 53 项均有唯一主阶段，v2 不进入当前进度。浏览器原型、mock、静态检查和构建成功不替代数据库、Windows OS、客户端协议或签名安装证据。

## Progress

**Execution Order:** 1 → 2 → 3 → 4 → 5 → 6 → 7

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. 安全保存与重启读取 | 4/4 | Complete    | 2026-09-09 |
| 2. 日常配置库与编辑历史 | 0/TBD | Not started | - |
| 3. 可恢复的数据与密钥迁移 | 0/TBD | Not started | - |
| 4. Windows 桌面常驻与健康状态 | 0/TBD | Not started | - |
| 5. 受控本地 REST | 0/TBD | Not started | - |
| 6. MCP stdio 与项目 Skill | 0/TBD | Not started | - |
| 7. Windows 可安装交付 | 0/TBD | Not started | - |

**Coverage:** 53/53 v1 requirements mapped exactly once; 0 orphaned; 0 duplicated. Phase 1 的 7 条需求已完成，其余需求仍待所属阶段验收。

---
*Last updated: 2026-09-10 after Phase 1 completion*

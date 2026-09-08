# Phase 1: 安全保存与重启读取 - Context

**Gathered:** 2026-09-07
**Status:** Ready for planning
**Source:** 用户 --auto @docs 文档输入，按 Phase 1 需求提取；非新增访谈结果。

<domain>
## Phase Boundary

用户在真实 Windows/Tauri 中离线编辑 JSON，首次保存前声明秘密，通过可信专用窗口录入，并原子保存修订、退出重启读取；过期更新明确冲突。覆盖 CORE-01–04、SAFE-01–03。首个任务必须是可验证的端到端 tracer（真实 UI→IPC→应用服务→磁盘 DB→读取），不能先堆完技术层。后续扩展秘密路径，全部阶段验收前不得宣称安全保存完成。
</domain>

<decisions>
## Implementation Decisions

### 保存与并发
- **D-01**: 在空间内创建唯一名称 JSON 配置，退出重启后读取同一对象与正文（CORE-01）。
- **D-02**: 正文、不可变修订、父修订、hash 与脱敏审计同一事务；崩溃或失败只留下全旧或全新状态（CORE-02）。
- **D-03**: 事务内核对 expected revision；双客户端竞争不静默覆盖，UI 保留失败草稿并显示可行动冲突（CORE-03）。

### 原生编辑与秘密隔离
- **D-04**: 真实 WebView2 本地 Monaco ESM/editor+JSON workers，断网 JSON 编辑与定位；服务端重验 JSON；最小 IPC AppManifest/permissions，无通用 shell/fs/SQL（CORE-04）。
- **D-05**: 秘密在首次持久化前声明；秘密值只能在独立可信 window/webview 录入，普通编辑器、历史与广播无秘密值；历史明文字段提升默认拒绝（SAFE-01）。
- **D-06**: Windows 用户范围 OS vault 保存随机根密钥，SQLite 保存 wrapped workspace DEK；AEAD nonce 随机且 AAD 绑定应用/版本/空间/配置/字段/keyset/generation（SAFE-02）。
- **D-07**: vault locked/unavailable/denied/cancelled、错 key、篡改或认证失败明确报错并失败关闭；不得输出部分明文、降级明文或留下部分业务提交（SAFE-03）。

### 贯穿约束与验证
- **D-08**: SQLite 单桌面 writer；真实文件库逐连接回读 WAL/FULL/foreign_keys/busy_timeout 与引擎版本，验证修复版本；没有生产代码可复用，不把浏览器原型当后端。
- **D-09**: 从首个实现起强制白名单日志、SecretRef DTO、共享用例、不暴露秘密读取；SAFE-07/QUAL-02/QUAL-06 整体闭合在 Phase 7。当前所有实际存在出口均需 canary 负向测试。
- **D-10**: 参考 docs/09 与 prototype/tokens.css 的工作台布局、键盘/焦点、错误、loading 和对话框规范；只交付本阶段真实功能，不放假装可用的未来功能。
- **D-11**: 验收需真实 Windows 进程、WebView2、OS vault、文件 SQLite、崩溃与重启证据；mock/静态/浏览器/构建不能替代。锁定所有直接依赖与工具链，运行时再核验实际引擎。

### the agent's Discretion
- Windows vault 在 Credential Manager 与用户范围 DPAPI 中选择可测试的明确实现；在研究中给出具体后端，不使用 machine-wide 保护。
- 工程目录、测试工具、npm 脚本与类型/函数名由计划定义，标为待创建；使用一个前端 lockfile。
- 单实例最小所有权和真正退出可作为基础依赖；完整托盘/自启 DESK 验收留 Phase 4。
- UI 具体实现依据既有 token 与可访问性，不引入不必要组件库；阶段内错误预算、JSON 深度/大小限制明确且可测试。
</decisions>

<canonical_refs>
## Canonical References

- `D:/Desktop/ConfigCenter/.planning/PROJECT.md`
- `D:/Desktop/ConfigCenter/.planning/REQUIREMENTS.md` — 7 条本阶段需求与持续约束。
- `D:/Desktop/ConfigCenter/.planning/ROADMAP.md` — Phase 1 主范围与后续归属。
- `D:/Desktop/ConfigCenter/docs/01-product-requirements.md` — FR-01–04、NFR 与验收。
- `D:/Desktop/ConfigCenter/docs/02-technical-architecture.md` — 模块、版本、SQLite、Monaco、权限。
- `D:/Desktop/ConfigCenter/docs/03-security-design.md` — 秘密边界、AEAD、vault、日志与负向矩阵。
- `D:/Desktop/ConfigCenter/docs/08-desktop-behavior.md` — 原生启动/退出、vault 锁定。
- `D:/Desktop/ConfigCenter/docs/09-prototype-spec.md` — UI 规范。
- `D:/Desktop/ConfigCenter/docs/prototype/tokens.css` — 现有视觉 token。
- `D:/Desktop/ConfigCenter/docs/quality-checklist.md` — 生产能力证据边界。
- `D:/Desktop/ConfigCenter/.planning/research/STACK.md` — 已核验版本候选；不等于组合构建成功。
</canonical_refs>

<specifics>
## Specific Ideas

Windows 10/11、单用户、应用 ID 仍为原始规划假设；本阶段不得将其写成用户已确认的发布合同。原型只读参考，保留 docs/PROMPT/其他未跟踪文件。现有路线图四个计划名仅候选；planner 可重排为真正 tracer-first 与 expansion。
</specifics>

<deferred>
## Deferred Ideas

五格式完整编辑、库搜索/标签/收藏/回收站/历史 diff/Schema/会话锁定为 Phase 2；导入、轮换、备份恢复 Phase 3；托盘和静默自启完整体验 Phase 4；REST Phase 5；MCP/Skill Phase 6；签名发布与全量性能验收 Phase 7。dotenv merge 冲突须 Phase 3 前决定。秘密替换/generation 的完整并发语义在 Phase 2 固定，但本阶段数据契约须保留 generation 与锁定 epoch，避免设计无法扩展。
</deferred>

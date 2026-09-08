---
phase: "01"
slug: "secure-save-reopen"
status: approved
shadcn_initialized: false
preset: none
created: "2026-09-07"
---

# Phase 1 — UI Design Contract

安全保存与重启读取。此文件规定待实现的视觉与交互合同；不是实现或验收通过声明。

## Design System

| Property | Value |
|----------|-------|
| Tool | none |
| Preset | not applicable |
| Component library | none；React 语义 HTML、本地 CSS、Monaco |
| Icon library | 本地单一 inline stroke SVG；装饰图标 aria-hidden；功能图标必须有可访问名称 |
| Font | 本地 Geist / IBM Plex Sans / Segoe UI；代码 JetBrains Mono / Cascadia Code / monospace；禁止 CDN 字体 |
| Visual source | docs/prototype/tokens.css 优先，其次 docs/09-prototype-spec.md、design-config.yaml、wireframe.md |

检测：2026-09-07 使用 FastCtx glob `**/{components.json,package.json,design-config.yaml,wireframe.md,SKILL.md}`，仅发现原型 design-config.yaml 和 wireframe.md。没有已安装组件包、生产组件、shadcn preset 或项目技能可枚举；因此省略 Component Inventory，不能把原型当已安装设计系统。`gsd-tools.cjs query agent-skills gsd-ui-researcher` 未返回技能。

shadcn gate：React/Vite 为计划技术栈，但用户已授权 `--auto @docs`，CONTEXT D-10 与 discretion 要求沿用既有 token、避免不必要组件库。本阶段选用手工组件，不初始化 shadcn；无需重复设计确认。所有以下组件责任均为待创建，不是包导出事实。

## Scope and Source Decisions

| Source | Applied decisions |
|--------|-------------------|
| 01-CONTEXT.md D-01–D-11 | JSON 唯一名称、原子保存、保留冲突草稿、离线编辑、独立秘密录入、vault 失败关闭、真实 Windows 证据、既有视觉、无未来假入口 |
| REQUIREMENTS.md | CORE-01–04、SAFE-01–03；SAFE-07/QUAL-02/QUAL-06 为当前实际路径持续约束 |
| .planning/research/STACK.md | Tauri/React/Monaco 本地 ESM 与 Rust 核心；版本候选仍需解析和原生验证 |
| docs/09 + prototype tokens/config/wireframe | 三栏、断点、纸面色、焦点、字体回退、状态和无庆祝 toast |
| 本次默认值 | 四字号/两字重子集、窄屏切换、秘密新建窗口尺寸、冲突与失败文案细节；均为设计决定 |

只显示最小空间选择、配置列表、新建 JSON、编辑、保存、定位问题、修订元数据及首次声明秘密。导航仅含本阶段可用的配置入口。不得显示可点击的搜索筛选、标签、收藏、归档、回收站、历史 diff、Schema 管理、秘密替换、导入导出、REST/MCP、托盘自启或设置健康页；这些在后续阶段实现。文案不得暗示这些能力已存在。

## Spacing Scale

生产 Phase 1 采用 4/8/16/24/32/48/64px 标准间距，保留原型的 4px 基线和空间层级。以下为生产语义 token，不修改 docs/prototype/tokens.css：原型 12px 列表/提示内边距映射为 16px，40px 空状态分组映射为 48px；32px 用于大分组间隔。

| Token | Value | Usage |
|-------|-------|-------|
| --spacing-xs | 4px | 图标与文字、标签与提示 |
| --spacing-sm | 8px | 工具栏按钮间距、紧凑行内部 |
| --spacing-md | 16px | 列表项内边距、提示条、表单项间距、窄屏页边距 |
| --spacing-lg | 24px | 对话框和桌面主区内边距 |
| --spacing-xl | 32px | 大分组间隔 |
| --spacing-2xl | 48px | 空状态图文分组 |
| --spacing-3xl | 64px | 大窗口空状态上边距 |

Exceptions: 无间距例外。原型 2px --space-3xs 不作为本阶段布局间距。1px 分隔线、2px 焦点描边属于绘制尺寸；圆角使用既有 4/6/8px。控件热区至少 44×44px，控件高度 44px；密集行允许视觉较矮但外层热区不重叠。

## Typography

仅使用四个字号：12、14、16、20px；仅使用 400、600 两个字重，包括 Monaco 和按钮。不启用原型 25px display 字号。

| Role | Size | Weight | Line Height |
|------|------|--------|-------------|
| Body / 表单输入 | 16px | 400 | 1.5 |
| Label / 按钮 / 列表名 | 14px | 600 | 1.5 |
| Heading / 窗口标题 | 20px | 600 | 1.2 |
| Metadata / 修订 / 行列 | 12px | 400 | 1.5 |
| Monaco / 字段路径 | 14px | 400 | 1.5 |

输入名称不省略；正文不因小屏缩小字号；字段路径和修订使用等宽回退。标题层级 h1 → h2 连续；区域名使用语义 label 或 heading。

## Color

直接使用 tokens.css 的 OKLCH 值，避免用 design-config.yaml 中较旧的 error/success 值覆盖。60/30/10 表示视觉分配目标，accent 为上限而非强制填满。

| Role | Value | Usage |
|------|-------|-------|
| Dominant (60%) | --color-paper: oklch(97% 0.008 80)；--color-paper-raised: oklch(99% 0.004 80) | 主画布、正文与表单纸面 |
| Secondary (30%) | --color-paper-muted: oklch(94% 0.008 80) | 导航、列表、工具栏与状态栏分区 |
| Accent (10% maximum) | --color-accent: oklch(52% 0.19 255)；soft: oklch(93% 0.035 255) | 当前窗口唯一主 CTA、当前选中对象背景/标记 |
| Focus | --color-focus: oklch(45% 0.20 255) | 所有键盘焦点 2px 外描边与 2px offset |
| Destructive / error | --color-error: oklch(46% 0.19 25)；soft: oklch(94% 0.035 25) | 放弃草稿的最终按钮、错误文字和错误边界；不是普通 CTA |
| Success | --color-success: oklch(39% 0.12 150) | 已保存文字和勾形状态图标 |
| Warning | --color-warning: oklch(48% 0.12 75) | 冲突、vault 锁定提示文字和图标 |
| Text | --color-ink: oklch(20% 0.012 250)；muted: oklch(43% 0.012 250) | 正文、辅助文字 |
| Control boundary | --color-control-border: oklch(50% 0.025 250) | 可交互输入框边界；浅 --color-rule 只作装饰分隔 |

Accent reserved for: 保存更改/创建配置（主窗口根据状态二选一）、保存配置与秘密（可信窗口）、选中配置、焦点。取消新建配置、取消秘密录入、关闭配置列表、校验 JSON、选择配置、退出应用、声明秘密均用中性次级样式。普通文本对比至少 4.5:1，必要边界/焦点至少 3:1；实现验收必须测量实际相邻颜色，原型注释不作证据。浅淡 --color-faint 不用于正文或关键信息。所有状态同时有文字及图标，不只依赖颜色。

## Layout and Component Responsibilities

视觉层级固定为：正文编辑区是第一焦点，占主区最大连续纸面；配置标题和紧邻的唯一主 CTA 为第二层；导航、列表辅助信息与底部状态为第三层。使用面积、既有字号/字重与克制 accent 建立层级，禁止导航装饰或状态色块抢占编辑器焦点。

| Surface / responsibility | Contract |
|--------------------------|----------|
| AppShell | 216px 左栏、320px 中栏、余宽主区；使用 min-width:0 防止编辑器撑宽；桌面分区各自纵向滚动 |
| SpaceSelector / ConfigList | 左栏放当前空间与配置入口；中栏标题“配置”、新建 JSON 操作及对象列表；无搜索过滤假入口。至少有一个可选择的本地空间；新配置表单明确空间 |
| ConfigRow | 名称、JSON 标记、选中标记；真实读取后才能显示已保存元数据。名称溢出单行省略，可聚焦查看完整名称 |
| EditorHeader / SaveToolbar | 当前配置名与空间，靠近正文放“校验 JSON”“声明秘密”“保存更改”；未保存新对象主 CTA 为“创建配置” |
| JsonEditor / ProblemsPanel | 本地 Monaco；底部显示问题数、当前修订、行列、保存状态；问题逐条可定位；无语法问题时只显示“问题 0” |
| NewConfigForm | 名称、空间、固定 JSON、初始正文；名称空白或同空间重名在字段下提示；禁止先持久化空壳再录秘密 |
| SecretDeclaration | 只输入 JSON 字段路径与声明元数据；不出现值输入。声明在首次持久化前完成；只允许核心认可的尚未明文入历史字段 |
| TrustedSecretWindow | 独立受控 Tauri window/webview，默认内容宽 480px、随系统工作区约束缩放；24px 内边距；字段值仅此处输入；详见安全边界 |
| ConflictPanel | 编辑器上方持续警示，保留旧 expected revision 与本地草稿，显示重新读取的入口；不做自动覆盖、自动合并或完整 diff |
| DraftDiscardDialog | 仅用于已存在的切换/重读/退出操作会丢失草稿时的最低限度保护；原生 HTML dialog 可用于普通非秘密确认 |

小于 960px：中栏默认收起，工具栏显示“选择配置”按钮，打开可关闭的列表面板；选定后回主区。小于 640px：左栏变顶部菜单，主区单列，工具栏换行，诊断位于编辑器下方。列表面板/顶部菜单关闭后焦点回触发按钮。320/375/414/768/1366/1440 CSS px 宽度与 Windows 125%/150%/200% 缩放均不得产生页面水平滚动；Monaco 内部代码横向滚动可以保留。可信窗口内容纵向滚动且底部操作始终可达，不能用固定高度裁切错误或按钮。

## Copywriting Contract

下列为实际 UI 文案；动态名称、路径、修订、计数均作为转义文本呈现。错误不得附带原始正文、秘密、token、vault blob 或未经筛选的底层异常。

| Element | Copy |
|---------|------|
| Primary CTA — saved object | 保存更改 |
| Primary CTA — new object | 创建配置 |
| New object entry | 新建 JSON 配置 |
| Empty state heading | 还没有配置 |
| Empty state body | 在当前空间创建一个 JSON 配置，保存后可在下次打开时继续使用。 |
| Unselected state | 选择一个配置，或新建 JSON 配置。 |
| Initial editor guidance | 请勿在编辑器中输入秘密值。先声明秘密字段，再在专用窗口中录入。 |
| Loading list / object / editor | 正在读取配置… / 正在读取正文… / 正在加载编辑器… |
| Read failed | 无法读取配置。请重试；此操作不会修改已保存内容。 |
| Editor initialization failed | 编辑器未能加载。请重试加载编辑器。 |
| Dirty / saving / saved | 未保存更改 / 正在保存… / 已保存 |
| Empty name | 请输入配置名称。 |
| Duplicate name | 当前空间已有同名配置。请修改名称后重试。 |
| Invalid JSON | JSON 格式不完整或无效。请修复问题面板中标记的位置后保存。 |
| Invalid JSON diagnostic | 第 {line} 行，第 {column} 列：{安全的诊断摘要} |
| Save failed — known rollback | 配置未保存。草稿仍保留，请检查提示后重试。 |
| DB busy | 数据库正忙，本次未保存。请稍后重试，草稿仍保留。 |
| Disk write failed | 无法写入本地数据。请检查磁盘空间和访问权限后重试，草稿仍保留。 |
| Unknown commit outcome | 暂时无法确认保存结果。请重新读取已保存状态；当前草稿仍保留。 |
| Conflict | 此配置已被其他窗口更新，本次更改未保存。草稿仍保留；请重新读取最新版本后再编辑。 |
| Conflict action | 重新读取最新版本 |
| Destructive confirmation | 放弃未保存更改？当前草稿将丢失，已保存内容保持不变。 |
| Confirmation actions | 继续编辑 / 放弃更改；普通切换或退出另提供“保存并继续”，冲突时不提供此项 |
| Secret declaration entry | 声明秘密 |
| Secret declaration explanation | 声明尚未保存为明文的字段，再到专用窗口录入秘密。普通编辑器只保留秘密引用。 |
| Secret window title | 为 {configName} 录入秘密 |
| Secret field label | {fieldPath} 的秘密值 |
| Secret window description | 秘密值不会显示在普通编辑器或历史中。确认后将与配置一起保存。 |
| Secret window CTA / pending | 保存配置与秘密 / 正在保存配置与秘密… |
| Missing secret input | 请录入已声明字段的秘密值，或取消本次保存。 |
| Secret reference status | 秘密引用 · 已配置 / 秘密字段 · 待录入 |
| Historical plaintext promotion | 此字段曾以明文保存，不能直接提升为秘密。请新建配置并在首次保存前声明秘密；还须显式清理旧配置历史。当前版本不提供历史清理功能，旧历史仍保留明文。 |
| Vault locked | 系统密钥存储已锁定，无法保存秘密。请解锁后重新录入；本次配置未保存。 |
| Vault unavailable | 系统密钥存储不可用，无法保存秘密。请恢复系统密钥存储后重试；本次配置未保存。 |
| Vault denied | 系统拒绝访问密钥存储，无法保存秘密。请检查当前用户权限后重试；本次配置未保存。 |
| Vault cancelled | 已取消系统密钥访问，本次配置未保存。需要保存时请重新录入秘密。 |
| Authentication failed | 秘密数据验证失败，本次操作已停止。请保留现有数据并检查可恢复备份。 |
| Secret window cancelled | 已取消秘密录入，配置尚未保存。 |
| Secret window stale | 配置版本已变化，本次秘密未保存。请返回配置重新读取最新版本后再录入。 |
| Cancel new / secret / list | 取消新建配置 / 取消秘密录入 / 关闭配置列表 |
| Close navigation | 关闭导航菜单 |
| Retry list / body / editor | 重新读取配置列表 / 重新读取配置正文 / 重新加载编辑器 |
| Retry known rollback | 重新保存配置 |
| Query unknown commit outcome | 查询保存结果 |
| Reopen secret entry after failure | 重新录入秘密 |
| Exit | 退出应用 |

“已保存”只在核心确认完整事务提交后显示，普通成功不弹 toast。未知提交结果不得显示“本次未保存”或自动无条件重试；先查询当前对象/修订，再保留草稿进入已保存或冲突处理。恢复备份的错误文案不附带本阶段尚不存在的备份按钮。

所有错误入口按目标使用上述具体按钮：列表读取失败→“重新读取配置列表”，正文失败→“重新读取配置正文”，Monaco 初始化失败→“重新加载编辑器”，已确认回滚的普通保存失败→“重新保存配置”，秘密失败→“重新录入秘密”。提交结果未知仅提供“查询保存结果”，确认结果后才允许重新保存；不使用裸“重试”或“取消”按钮。

## Interaction and Native Secret Boundary

1. 新建表单默认 JSON 正文 `{}`，但对象直到有效完整提交才创建。普通保存须在 Rust 重新校验 JSON、名称与 expected revision；客户端按钮状态只是引导，不能替代核心拒绝。新对象重复点击只发起一次在途保存。
2. 一旦开始保存，冻结提交快照并短暂禁用编辑、选择、重复保存与秘密声明；显示文字 loading 和 aria-busy，不预先增加修订。成功才更新持久化正文和修订并恢复焦点；失败恢复原草稿和控件。不得在保存中丢弃草稿或取消一个已提交操作的 UI 结果。
3. 点击“声明秘密”只传字段路径和绑定目标的元数据。主窗口不得接收、转发、缓存、日志记录或广播秘密值；普通 Monaco model、undo stack、DTO 和历史只能包含领域定义的 SecretRef。不能根据掩码字符串长度推断真实秘密长度。
4. 历史明文字段提升由核心拒绝；按 docs/01 FR-04 指引新建配置并显式清理旧历史，Phase 1 尚无清理 UI，必须说明旧历史仍在，不显示虚假的清理按钮。不能用新字段名、隐藏旧修订、替换主窗口字符串或清空 undo 来宣称历史已安全。若用户已把未持久化的秘密粘入主编辑器，不能承诺其此前未经过普通窗口；提示放弃该草稿并从新建配置的专用秘密入口重新录入，不把这一情况描述为隔离成功。
5. 秘密录入是由核心创建并绑定配置/字段/expected revision/会话的独立可信 Tauri window/webview；其专属 capability 才能提交秘密。普通 `<dialog>`、overlay、iframe、CSS 模糊、浏览器窗口模拟均不构成隔离。主窗口等未经授权的 webview 直接调用高权限命令必须被拒绝。
6. 专用窗口输入默认掩码，无 reveal、复制旧值或读取旧秘密入口；禁用 autocomplete/spellcheck；只允许用户在此输入。关闭、取消、失败、权限变化或过期后销毁输入状态并关闭失效会话；尽力清理短期值，不承诺 WebView/OS 内存取证绝无残留。重试要求重新录入，禁止返回主窗口“保存为明文”。
7. 用户通过“保存配置与秘密”确认一次原子提交；表单所有已声明秘密齐备、版本未过期、vault/AEAD 成功才提交配置/引用/密文/修订/审计。vault 和认证错误无部分业务提交；主窗口只收到脱敏成功/失败结果，失败保留非秘密草稿。独立窗口消失或应用退出也不得出现部分明文保存。
8. Ctrl+S 在主窗口保存当前 JSON，在可信窗口只作用于该窗口的完整提交；不得冒泡触发两个保存。无变化、加载未完成、校验失败或在途时不发起提交。Ctrl+K 与 Ctrl+Shift+P 未有真实功能前不注册假提示；Monaco 保留适用的本地编辑快捷键。
9. Tab/Shift+Tab 顺序为区域切换→空间→新建/列表→名称/工具栏→编辑器→问题→状态中的可操作项。编辑器提供可发现的 Tab 焦点移动模式及键盘离开路径；不能困住键盘用户。问题条目 Enter 定位行列并聚焦 Monaco；诊断包括文本位置，不只红波浪线。
10. 普通 dialog 打开后焦点到安全动作或首个无效字段，背景 inert。新建表单的 Escape/关闭按钮与“取消新建配置”等价；草稿确认的 Escape/关闭按钮与“继续编辑”等价。配置列表使用“关闭配置列表”，导航菜单使用“关闭导航菜单”；关闭后回触发按钮。独立秘密窗口激活后焦点到秘密输入，提交前 Escape/关闭按钮与“取消秘密录入”等价；在途显示不可取消状态直到结果返回，不能暗示事务被中止。窗口关闭后主窗口焦点回声明按钮或安全结果区域。图标关闭按钮也使用这些具体可访问名称。
11. 已有脏草稿的切换/退出/重新读取先确认；默认“继续编辑”。冲突重新读取的最终放弃必须二次确认，不能只点冲突按钮就覆盖本地草稿。最低限度保护不意味着 Phase 2/3 的完整 EDIT-03 或导入覆盖保护已完成。
12. 使用 label、aria-describedby、aria-invalid；错误摘要 role=alert，保存状态 aria-live=polite；在状态变化时通知一次，不逐键播报全部 JSON。弹窗拥有可访问名称；列表采用语义列表内按钮和 aria-current，不伪装完整 tree/grid。图标按钮有文字 accessible name。
13. 动效仅按钮 120ms、面板/普通 dialog opacity 220ms；focus ring 立即显示。prefers-reduced-motion 下停用这些过渡，loading 仍有静态文字。禁止跳动状态条、庆祝动画和布局位移。

## UI Considerations

确定性 ui-consideration-probe.cjs 已运行，6 个明确元素组（含多种分类）产生 37 项适用状态；全部 resolved / explicit，无 dismissed、backstop 或 unresolved。合同覆盖不代表实现验证已通过。原始输入与报告见 01-ui-elements.json、01-UI-PROBE.json；逐项结果见 01-UI-COVERAGE.json。各项须提升到 PLAN must_haves，并在验收中提供证据。

| ID | Element | Category | Status | Verification | Acceptance criterion |
|---|---|---|---|---|---|
| UIC-01 | UI-01 | empty | resolved | explicit | 配置列表为空显示“还没有配置”和“新建 JSON 配置”；未选择对象显示选择提示。 |
| UIC-02 | UI-01 | loading | resolved | explicit | 空间/列表读取期间显示“正在读取配置…”，禁止针对尚未加载对象保存。 |
| UIC-03 | UI-01 | error | resolved | explicit | 读取失败显示“无法读取配置。请重试；此操作不会修改已保存内容。”及“重新读取配置”，保留当前草稿。 |
| UIC-04 | UI-01 | populated | resolved | explicit | 列表显示真实名称、JSON 标记、选中状态，选择后读取该对象正文与修订。 |
| UIC-05 | UI-01 | partial | resolved | explicit | 对象数据未完整加载前禁用保存；缺可选时间显示“—”。 |
| UIC-06 | UI-01 | overflow | resolved | explicit | 列表独立纵滚，960px 以下折叠为可关闭列表面板，640px 以下导航转顶部菜单；页面不横滚。 |
| UIC-07 | UI-01 | zero-one-many | resolved | explicit | 零项显示空态，一项沿用列表结构，多项滚动且选中项保持可见，计数为“{count} 项”。 |
| UIC-08 | UI-01 | long-text | resolved | explicit | 长名称单行省略但可用键盘查看全文；导航文字换行或重排，不缩小44px热区。 |
| UIC-09 | UI-02 | empty | resolved | explicit | 新建正文默认 {}；空白名称或无效/空 JSON 阻止提交并给出字段或行列诊断。 |
| UIC-10 | UI-02 | loading | resolved | explicit | 保存期间冻结提交快照、禁用编辑/选择/重复保存/声明，文字为“正在保存…”且 aria-busy。 |
| UIC-11 | UI-02 | error | resolved | explicit | 重名、无效 JSON、DB busy、磁盘失败保持草稿，错误用文案表对应行；未知结果先“查询保存结果”，不直接重试写入。 |
| UIC-12 | UI-02 | partial | resolved | explicit | 缺名称、空间或有效正文不能提交；未录完声明的秘密不能普通保存。 |
| UIC-13 | UI-02 | long-text | resolved | explicit | 输入可定位完整名称，正文仅 Monaco 内部横滚，标签/按钮可换行；页面在规定宽度不横滚。 |
| UIC-14 | UI-03 | empty | resolved | explicit | 已声明秘密值为空时显示“请录入已声明字段的秘密值，或取消本次保存。”，不创建部分配置。 |
| UIC-15 | UI-03 | loading | resolved | explicit | “保存配置与秘密”期间显示完整提交中状态，冻结表单，不能重复提交或声称取消在途事务。 |
| UIC-16 | UI-03 | error | resolved | explicit | vault locked/unavailable/denied/cancelled、认证失败或版本过期显示对应安全文案，销毁值与失效会话；主窗口保留非秘密草稿。 |
| UIC-17 | UI-03 | populated | resolved | explicit | 专用窗口列出配置名、字段路径与掩码输入；无 reveal/复制；主窗口只见引用配置状态。 |
| UIC-18 | UI-03 | partial | resolved | explicit | 多秘密字段必须全部齐备并通过核心验证后才一次原子提交；中途取消无部分业务提交。 |
| UIC-19 | UI-03 | overflow | resolved | explicit | 专用窗口内容纵向滚动且底部动作可达，长字段路径换行，不裁切错误或按钮。 |
| UIC-20 | UI-03 | zero-one-many | resolved | explicit | 无声明不打开值输入窗口；一个字段正常录入，多个字段按声明顺序列出并单次原子提交。 |
| UIC-21 | UI-03 | long-text | resolved | explicit | 配置名、路径与安全错误 overflow-wrap:anywhere；秘密输入不把值回显为普通文本或传给主窗口。 |
| UIC-22 | UI-04 | empty | resolved | explicit | 无诊断仅显示“问题 0”，不显示成功庆祝提示。 |
| UIC-23 | UI-04 | loading | resolved | explicit | JSON 校验在途不伪造新诊断或保存成功；保持当前正文并显示校验中的非阻塞状态。 |
| UIC-24 | UI-04 | error | resolved | explicit | 校验失败显示安全摘要与可行动入口，无原始正文或底层异常；不允许绕过 Rust 校验保存。 |
| UIC-25 | UI-04 | populated | resolved | explicit | 每条诊断含行、列、规则或安全摘要；Enter 定位并聚焦 Monaco。 |
| UIC-26 | UI-04 | partial | resolved | explicit | 诊断缺少可定位坐标时以不可定位的安全摘要呈现，不捏造行列；其他完整诊断仍可操作。 |
| UIC-27 | UI-04 | overflow | resolved | explicit | 问题区独立纵滚，长摘要换行，诊断列表不撑宽主区域。 |
| UIC-28 | UI-04 | zero-one-many | resolved | explicit | 零诊断显示问题0，一条与多条使用相同可键盘操作列表，计数准确。 |
| UIC-29 | UI-04 | long-text | resolved | explicit | 长摘要或规则文本换行且不遮挡定位动作，热区不缩小。 |
| UIC-30 | UI-05 | empty | resolved | explicit | 无冲突或脏草稿时不显示确认面板；真正无变化的 Ctrl+S 不提交。 |
| UIC-31 | UI-05 | loading | resolved | explicit | 重新读取或查询保存结果期间禁用重复动作，不丢弃草稿；先等结果再判断状态。 |
| UIC-32 | UI-05 | error | resolved | explicit | 冲突保持旧 expected revision 和草稿；重新读取不能直接覆盖草稿，丢弃前明确确认。 |
| UIC-33 | UI-05 | partial | resolved | explicit | 提交结果未知时显示“暂时无法确认保存结果”，查询持久状态后再处理，不能宣称未保存或无条件重试。 |
| UIC-34 | UI-05 | overflow | resolved | explicit | 面板与普通确认对话框内容换行/纵滚，错误及按钮在小屏和缩放下可达。 |
| UIC-35 | UI-05 | long-text | resolved | explicit | 配置名与错误作为转义文本，标题和正文换行；“继续编辑”默认安全焦点，关闭后返回触发按钮。 |
| UIC-36 | UI-06 | overflow | resolved | explicit | 标题/状态/引用/错误允许换行或可聚焦展开，长修订不撑破三栏；仅 Monaco 代码区可横滚。 |
| UIC-37 | UI-06 | long-text | resolved | explicit | 长中文、无空格路径和修订以 overflow-wrap:anywhere 呈现；不缩小字号、不隐藏关键错误动作。 |

## Verification Contract

| Gate | Required evidence |
|------|-------------------|
| Visual / keyboard | 既有配色、尺寸、四字号两字重；列出的宽度与 Windows 缩放；仅键盘完成新建、定位 JSON 错误、声明秘密、保存、取消、冲突恢复、退出重开；实测文本/边界/焦点对比与 reduced motion |
| State matrix | 空/一/多对象；加载延迟和失败；重名/无效 JSON；DB busy/磁盘失败；提交结果未知；双客户端过期 revision；草稿保留；多秘密字段中途取消；长文本不遮挡按钮 |
| Native isolation | 真实 Windows Tauri/WebView2 运行，独立 window/webview 权限绑定，普通与未授权窗口调用秘密命令失败；canary 在主 DOM/model/undo/DTO/广播/日志/错误/普通历史/WAL 无明文；不可把浏览器 modal 验证当此门槛 |
| Real save/reopen | 断网加载本地 Monaco JSON worker、错误定位与服务端重验；真实磁盘 SQLite 完整事务；正常退出重开相同对象/正文；故障/崩溃后全旧或全新；两客户端竞争不能静默覆盖 |
| Vault failures | 用户范围实际 OS vault 路径；locked/unavailable/denied/cancelled 与认证失败逐项明确错误；无明文降级或部分结果；模拟 fault injection 与原生成功证据分别记录 |

截图和浏览器组件测试只能证明相应视觉与状态行为。真实 Windows 包/WebView2、vault、权限、文件 DB、崩溃/重开证据是 Phase 1 完成门槛；签名、离线安装升级、托盘自启及全量性能归后续阶段，不提前宣称通过。QUAL-03 最终跨全部页面验收仍归 Phase 7，但本阶段可见路径必须遵守上述可访问性合同。

## Registry Safety

| Registry | Blocks Used | Safety Gate |
|----------|-------------|-------------|
| none | none | not applicable — 2026-09-07 未初始化 shadcn、未声明或下载第三方 registry/block |

## Checker Sign-Off

- [x] Dimension 1 Copywriting: PASS
- [x] Dimension 2 Visuals: PASS
- [x] Dimension 3 Color: PASS
- [x] Dimension 4 Typography: PASS
- [x] Dimension 5 Spacing: PASS
- [x] Dimension 6 Registry Safety: PASS
- [x] Dimension 7 Inventory Provenance: PASS

**Approval:** approved — 2026-09-08 独立 checker 七维全部 PASS；随后已运行 canonical UI state probe，37/37 项 resolved / explicit。Tool:none 库存枚举不适用。

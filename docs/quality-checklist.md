# 质量核验清单

## 文档覆盖

- [x] PRD 包含目标、边界、角色、业务流程、功能需求、验收条件、非功能需求和版本范围。
- [x] 技术方案覆盖 Tauri V2、SQLite、Monaco、托盘、静默自启、REST、MCP、Skill、导入导出。
- [x] 安全方案规定秘密必须先声明后持久化，数据库只保留密文和引用，秘密值不进入历史、日志、REST 或 MCP。
- [x] REST 与 MCP 采用独立权限边界，默认关闭网络接口。
- [x] 导入先预检、再处理冲突、最后原子提交；纯文本不开放字段合并。
- [x] 文档索引中的本地链接可解析。
- [x] REST operation 使用的 Scope 全部在规范表声明，每个端点有唯一授权规则。
- [x] Skill 路由中的 MCP 工具全部存在于 MCP 工具表，导出统一命名为 `export_create`。
- [x] `workspace`/“空间”、revision/ETag、归档/回收站、secret request、导入导出和 P0/P1 传输术语一致。
- [x] `CONFIRMED`、`DESIGN DECISION`、`ASSUMPTION`、`OPEN QUESTION` 状态不混用。

## 原型覆盖

- [x] 配置库：搜索、格式/空间/状态筛选、收藏、归档、回收站、选择和只读状态。
- [x] 编辑器：编辑、格式化、校验、保存、问题/修订切换。
- [x] 密钥保险箱：锁定、设置/替换、空值错误和修复反馈。
- [x] 版本历史：选择修订、差异预览、恢复入口。
- [x] 导入导出：选择、预检、冲突策略、确认和结果态。
- [x] 接口中心：REST、MCP、Skill 固定面板和秘密边界提示。
- [x] 设置：托盘/自启、安全、Monaco、SQLite 与备份。
- [x] 窄屏导航和配置列表均可达；命令面板与主要快捷键可用。

## 自动检查

在项目根目录执行：

```powershell
node --check .\docs\prototype\prototype.js
node .\docs\prototype\validate.mjs
```

自动检查必须满足：JavaScript 语法通过、HTML `id` 无重复、本地 CSS/JS 引用存在、Markdown 链接与 inline-code 项目路径无缺失、REST 无未声明 Scope、Skill 无未知 MCP 工具、REST 章节顺序正确。

## 实现阶段仍需验证

- [ ] 在真实 Tauri WebView2 中验证 Monaco worker、输入法、剪贴板和大文件性能。
- [ ] 在 Windows 安装包中验证托盘、单实例、开机静默自启及系统回读。
- [ ] 用真实 Windows Credential Manager/DPAPI 验证密钥轮换、备份恢复和失败关闭。
- [ ] 对 REST/MCP 做权限矩阵、并发写入、限流、审计脱敏和协议兼容测试。
- [ ] 对 SQLite 3.51.3 或带对应修复的受支持分支执行迁移、WAL、备份和恢复演练。

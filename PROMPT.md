
## GSD

```
安装GSD： npx @opengsd/gsd-core@latest --codex --global

/gsd-update
/gsd-update --reapply

@新项目
# 创建项目规划
/gsd-new-project --auto @docs/prd.md
# 为复杂 Phase 补充规格（大型项目推荐）
/gsd-spec-phase 1
# 讨论方案决策
/gsd-discuss-phase 1
# 生成计划
/gsd-plan-phase 1
# 执行
/gsd-execute-phase 1
# 代码审查
/gsd-code-review 1 --depth=standard
# 验证
/gsd-verify-work 1
# 交付
/gsd-ship 1
# 继续下一个Phase
/gsd-progress --next

@老项目
# 启动 Brownfield Onboarding
/gsd-onboard
# 构建代码库地图
/gsd-map-codebase
# 检查并调整代码库地图.planning/codebase/
/gsd-map-codebase
# 重新 Onboard 并创建有限范围的项目
# /gsd-new-project
/gsd-spec-phase 1
# 讨论方案决策
/gsd-discuss-phase 1
# 生成计划
/gsd-plan-phase 1
# 执行
/gsd-execute-phase 1
# 代码审查
/gsd-code-review 1 --depth=standard
# 验证
/gsd-verify-work 1
# 交付
/gsd-ship 1
# 继续下一个Phase
/gsd-progress --next
```
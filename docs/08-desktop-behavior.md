# ConfigCenter 桌面行为设计

## 1. 状态模型

| 事件 | 当前状态 | 行为 |
|---|---|---|
| 普通启动 | 无实例 | 创建托盘与隐藏窗口，初始化完成后 show/focus |
| `--silent` 启动 | 无实例 | 保持窗口不可见，不抢焦点，仅显示托盘 |
| 普通二次启动 | 已有实例 | show → unminimize → focus |
| `--silent` 二次启动 | 已有实例 | 不改变窗口可见性或焦点 |
| 点击关闭 | 主窗口可见 | prevent_close + hide |
| 托盘“打开” | 任意 | show → unminimize → focus |
| 托盘“退出” | 任意 | 设置 quitting 标记并 `app.exit(0)` |
| OS 关机/注销 | 任意 | 快速刷盘/关闭，不弹确认阻塞系统流程 |

Tauri 托盘需要 `tray-icon` feature，可在 Rust/JavaScript 创建；本方案放在 Rust 以减少前端权限并保留可靠退出入口。参见 [System Tray](https://v2.tauri.app/learn/system-tray/)。

## 2. 托盘菜单

- 打开 ConfigCenter
- 快速搜索…（普通唤醒并聚焦搜索框）
- 锁定秘密（立即清除内存中的解密缓存）
- 接口状态：REST/MCP 开/关，只读显示
- 启动时显示窗口（可选，与静默自启语义分离）
- 退出

跨平台不得把关键操作绑定在托盘 hover、双击或标题上，因为事件支持存在差异；菜单项是权威入口。

## 3. 关闭到托盘

```rust
on_window_event(|window, event| {
  if is_main(window) && matches!(event, CloseRequested { .. }) && !state.quitting {
    api.prevent_close();
    window.hide();
  }
})
```

“退出”不能调用普通 window close，否则会再次被拦截；应设置 `quitting` 并直接退出应用。首次关闭到托盘可显示一次非打扰提示，之后不重复。

## 4. 开机静默自启

- 默认关闭，设置页由用户显式开启。
- 使用 Tauri autostart 插件注册 `--silent`；插件只负责启动，不定义静默行为。
- 主窗口初始 `visible:false`，不能先显示再 hide，以免闪窗。
- 设置页显示 OS 回读状态，不只显示数据库期望值。
- 禁用、卸载、升级路径都要清理/迁移注册；不请求管理员权限，不写 HKLM。
- 系统可能延迟或调整启动顺序，客户端连接需有界重试。

Tauri autostart 支持携带启动参数，前端命令默认受 permission 控制，参见 [Autostart](https://v2.tauri.app/plugin/autostart/)。

## 5. 单实例

- `single-instance` 作为第一个 Tauri plugin 注册。
- 回调接收第二实例 args/cwd，但所有路径和参数重新验证。
- 20 个并发启动只保留一个权威进程。
- Linux Snap/Flatpak 需要单独验证 D-Bus manifest 权限。

参见 [Single Instance](https://v2.tauri.app/plugin/single-instance/)。

## 6. 锁定与会话

- 应用启动时 vault 为 locked/uninitialized；需要秘密操作时按平台流程解锁。
- 手动“锁定秘密”、系统锁屏、睡眠或配置的空闲超时会清除内存 key/secret cache。
- 非秘密配置仍可在 vault 锁定时查看和编辑；涉及 secret binding 的提交返回明确错误。
- 托盘图标/菜单文本可显示“已锁定”，不用仅靠颜色。

## 7. 平台差异

| 平台 | 重点 |
|---|---|
| Windows | WebView2 版本、Credential Manager/DPAPI、安装包升级、自启真实状态 |
| macOS | Keychain 提示、LaunchAgent/登录项、签名/公证、Dock 行为 |
| Linux | Secret Service 可用性、AppIndicator/托盘差异、WebKitGTK、D-Bus 沙箱权限 |

## 8. 验收

- [ ] 关闭窗口后任务栏窗口消失、进程和托盘仍在；托盘退出真正结束进程。
- [ ] OS 重启静默启动无闪窗、不抢焦点、不出现任务栏按钮；手工启动仍显示。
- [ ] 用户在系统设置禁用自启后，应用回读为禁用且不擅自恢复。
- [ ] 二次普通启动唤醒；二次 silent 不改变焦点。
- [ ] 关机/注销不被“未保存”弹窗无限阻塞；数据库保持一致。
- [ ] 窗口隐藏/显示 100 次，Monaco layout 正确且无重复 listener/model/worker 泄漏。
- [ ] 锁屏/手动锁定后 secret cache 清除，非秘密功能可继续使用。
- [ ] 数据库恢复时进入维护态，REST/MCP 停止接单、事务排空、连接池关闭后才执行平台替换。

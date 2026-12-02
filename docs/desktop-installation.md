# config-center / 配置中心安装与打包

桌面程序名为 `config-center`，中文显示名为「配置中心」，命令行工具名为 `config-center-cli`。应用标识保持 `xyz.131494.configcenter`，品牌和可执行文件名变更不会迁移或删除原有配置数据库。所有图标使用同一份描边已转为路径的 `CONF` 字标，无需系统字体或在线资源。

## Windows

在已安装项目固定版本 Node、Rust MSVC 工具链和 WebView2 的 Windows 机器运行：

```powershell
npm ci
npm run bundle
```

`beforeBuildCommand` 先构建前端，再执行 `npm run build:cli`。CLI 构建固定使用 `cargo build --manifest-path src-tauri/Cargo.toml --locked --release --bin config-center-cli`，并从 Cargo 返回的实际产物路径复制到 `src-tauri/target/cli-bundle/`。此 staging 目录不参与版本管理。NSIS 安装器输出到 Cargo target 下的 `release/bundle/nsis/`。

安装器按机器安装，要求管理员权限，将桌面应用安装到用户选择的目录，并将 CLI 安装到 `%WINDIR%\System32\config-center-cli.exe`。在 64 位 Windows 上显式关闭 NSIS 的文件系统重定向，避免误写入 SysWOW64。System32 已在系统 PATH 中，安装后可在终端运行 `config-center-cli --help`。安装不会修改 PATH。

安装目录保留 `cli\config-center-cli.exe` 作为所有权校验副本；注册表以应用标识记录其安装目录。安装器拒绝覆盖其他来源或已被替换的全局 CLI。升级时需要保留原安装目录；如需更换安装目录，先卸载旧版本。卸载只删除所有权记录与安装目录均匹配、且与安装副本逐字节相同的全局 CLI；被其他程序替换的文件会保留。复制、验证或删除失败会显示原因并中止。旧版未安装全局 CLI 的桌面安装不需要迁移该记录。

更新前请从托盘退出旧版实例。Windows 自启动项继续使用中文名「配置中心」，
启动命令跟随当前 `config-center.exe` 路径更新，并对包含空格的路径加引号；
保留系统启动设置中的禁用选择。

`npm run bundle` 明确选择 NSIS，因为全局 CLI 的安装和卸载逻辑位于 NSIS hook 中。不要使用未配置 CLI 安装行为的 MSI 分发此功能。项目未执行代码签名；生成安装器不等于已完成真实管理员安装、升级和卸载验收。

## Linux

在 Linux 构建环境安装 Tauri 所需系统开发库后运行：

```sh
npm ci
RUSTUP_TOOLCHAIN=1.94.0 npm run bundle:linux
```

仓库工具链文件固定了 Windows MSVC 主机，Linux 构建需用上述环境变量选择本机
Rust 1.94.0 工具链，并安装 GTK 3/WebKitGTK 4.1 等原生依赖。

deb/rpm 包直接包含 `/usr/local/bin/config-center-cli`，由包管理器安装和卸载。打包 CLI 与桌面应用使用同一目标平台；交叉编译时通过 `CARGO_BUILD_TARGET` 或 `TAURI_ENV_TARGET_TRIPLE` 为 CLI 指定相同的 Rust target。CLI staging 始终为 release 产物。

AppImage 将 CLI 放在镜像内部的 `/usr/bin/config-center-cli`，**不会将 CLI 安装到宿主机**。需要宿主机命令时，可从构建产物或 `--appimage-extract` 解包后的 `squashfs-root/usr/bin/config-center-cli` 手动安装：

```sh
sudo sh scripts/install-cli-linux.sh src-tauri/target/cli-bundle/config-center-cli
config-center-cli --help
```

脚本拒绝覆盖已有的命令文件或符号链接。通过该脚本安装的独立副本需手动移除；deb/rpm 安装的副本应使用包管理器卸载。AppImage 的挂载或删除不改变宿主机 `/usr/local/bin`。

## 图标更新

编辑 `scripts/app-icon.svg` 后执行 `npm run icons`，使用项目已有的 Tauri CLI 生成 `icon.png`、`icon.ico`、`icon.icns`，并同步 WebView favicon `public/conf.svg`。字母全部使用确定的矢量路径，桌面可执行文件、窗口、任务栏、托盘和安装/卸载器共享 `CONF` 品牌。原生窗口和托盘应使用 Tauri 默认应用图标。

`icon.png`、`icon.ico` 和 `icon.icns` 均纳入版本管理，其余图标生成中间文件留在 target 下。图标生成不需要安装新依赖。

## 原生验证

`scripts/verify-tests.ps1` 验证核心、CLI/socket 和前端状态测试；
`scripts/verify-native.ps1 -Scenario desktop` 在隔离的真实 WebView2 窗口中检查
水平设置标签、GridView 持久化、右键菜单阻止、最大化/最小化/关闭到托盘、
第二实例退出和重启后的窗口尺寸/位置恢复。测试使用独立应用标识、随机 HTTP
端口及测试目录，不激活已安装实例，也不注册真实系统自启动。

`scripts/verify-production.ps1` 记录打包前的生产构建。Tauri 打包时可能重新编译，
并将安装器主程序中的 `__TAURI_BUNDLE_TYPE_VAR_UNK` 改为 `NSS`，所以打包前的
SHA256 不能直接用于安装器载荷。安装包应另外解包核对：主程序只允许该三字节
标记差异，安装钩子内的 CLI 应与 staging 文件逐字节一致，并再次扫描测试钩子、
执行 CLI 的 `--help` / `--version`。本次核验记录在
`artifacts/phase-01/production-bundle.json`；该检查不会执行管理员安装或写入 System32。

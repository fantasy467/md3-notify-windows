# md3-notify-rust (Phase 1 骨架)

轻量原生 Windows Material Design 3 通知工具：**Rust + Slint + windows-rs（无 WebView，不使用 Tauri / Electron / WebView2）**，目标常驻内存 10–35 MB。

该分支（`feat/rust-rewrite`）为 Rust 重写线；`main` 上的 PowerShell 脚本、`README.md`、`README.en.md` 与 `screenshots/` 保持原样不动。

## Phase 1 已包含
- **零 WebView 原生弹窗**：`ui/toast.slint` 无边框、置顶、透明背景的 Material Design 3 圆角通知卡片，支持点击关闭与定时隐藏
- **兼容现有 `md3_config.json`**：支持全部原有字段，并用 `#[serde(flatten)]` 保留 `_说明_*` 注释键及扩展字段，新增 `HistoryMaxItems`（默认 `50`）
- **历史记录轻量化**：读写同目录 `notify_history.json`，取消任何启动预热，默认上限 **`50` 条**（`HistoryMaxItems`）
- **原生文件夹监控**：`notify`（`ReadDirectoryChangesW`）监控配置目录，过滤 `.tmp` / `.crdownload` / `.part` / `.opdownload` / `.syncthing.*` / `~$*`，4 秒窗口防抖去重，新增文件写入历史并弹出卡片
- **系统托盘**：复用 `assets/app_icon.ico` / `assets/app_icon_hidden.ico`（由仓库根目录现有图标拷贝而来），菜单含显示/隐藏投屏、通知历史（按需加载）、打开配置文件、退出；无控制台黑框（`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`）
- **轻量 `Sunshine ▸` 子菜单（预留，不内置 Sunshine 本体）**：
  - 「打开 Web 控制台」：通过系统默认浏览器打开 `https://localhost:47990`
  - 「启动 / 停止 / 重启 Sunshine 服务」：按需控制 Windows 服务 `SunshineService`；仅在点击服务控制时通过 `ShellExecuteW("runas")` 弹出一次 UAC 提权，主程序常驻普通权限，不申请、不常驻管理员权限
- **GitHub Actions 自动编译**：`.github/workflows/build-rust.yml`（`windows-latest`）执行 `cargo build --release`，产出 Artifact `md3-notify-rust-windows-x64`（`md3-notify.exe` + 两枚 `.ico`）

## 后续分期

### Phase 2：事件驱动与常驻能力补齐
- **剪贴板监听**：`AddClipboardFormatListener` 事件驱动（替代轮询），复用现有 `WatchedApps` 判断与卡片展示逻辑
- **手机通知**：WinRT `UserNotificationListener` 接入，`NotifDisplayMs` / `NotifSoundEnabled` / `NotifSoundFile` 生效
- **历史记录窗口**：按需创建的 Slint 历史窗口（托盘点击「通知历史」时才实例化，常驻阶段不预热）
- **发送到手机**：零黑框 `send_to_phone`（沿用 KDE Connect `DeviceId` / `DeviceLabel` 与 `SendSuccessMs`）
- **scrcpy 托管**：`ShowWindow` / `SetForegroundWindow` 实现的秒显秒隐、全局热键（`ToggleHotkey`，默认 `Alt+.`）、绿/蓝双态托盘图标（复用 `app_icon_hidden.ico`）
- **Syncthing 轻量化托管（替代 SyncTrayzor 外壳）**：
  - **不重写 Syncthing 协议**，只做进程托管——像托管 scrcpy 一样管理用户本机现有的 `syncthing.exe`
  - 支持在后台**静默拉起 / 关闭**用户本地现有的 `syncthing.exe`：固定参数 `--no-browser --no-console`，通过 `CREATE_NO_WINDOW`（以及 `--no-console`）隐藏窗口，不开控制台黑框
  - **沿用用户原有 Syncthing 配置目录、证书与设备配对**（不新建配置、不改写配置，仅托管进程）
  - 托盘菜单新增：
    - 「启动 / 停止 Syncthing」（托管开关，退出时可一并静默关闭由其拉起的进程）
    - 「打开 Syncthing 控制台」：用系统默认浏览器打开本地 Web UI（默认 `http://127.0.0.1:8384`，可配置）
  - 托盘可显示 Syncthing 运行状态（可选复用 `SyncTrayzorFolder` 作为同步目录快捷入口）
- **Sunshine 托盘增强（沿用 Phase 1 预留的 `Sunshine ▸` 子菜单）**：服务状态探测与状态图标、服务不存在时禁用控制项并提示安装路径，Web 控制台地址可配置

### Phase 3：设置中心与打包切换
- 5 标签页 Slint 设置窗口（含 KDE Connect 设备下拉懒加载、Syncthing 路径 / Web UI 地址 / 托管开关配置）
- 定时关机倒计时悬浮胶囊
- Inno Setup 打包切换（替换 PowerShell 安装脚本）
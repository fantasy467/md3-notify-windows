# md3-notify-rust（Phase 2）

轻量原生 Windows Material Design 3 通知工具：**Rust + Slint + windows-rs（无 WebView，不使用 Tauri / Electron / WebView2）**，目标常驻内存10–35MB。

该分支（`feat/rust-rewrite`）为 Rust 重写线；`main` 上的 PowerShell 脚本、`README.md`、`README.en.md` 与 `screenshots/` 保持原样不动。

## Phase 1 + Phase 2 已包含

### 基础能力（Phase 1）
- **零 WebView 原生弹窗**：`ui/toast.slint` 无边框、置顶、透明背景的 Material Design 3 圆角通知卡片，支持点击关闭与定时隐藏
- **配置兼容（`src/config.rs`）**：完全兼容现有 `md3_config.json` 的所有字段，使用 `#[serde(default, rename_all = "PascalCase")]` + `#[serde(flatten)]` 保留原有 `_说明_*` 注释键及扩展字段
- **历史记录轻量化（`src/history.rs`）**：读写同目录 `notify_history.json`，**无启动预热**，默认上限 **50条**（`HistoryMaxItems`），与 PowerShell 版字段同构（`Time / Kind / Source / Title / Body / Full / TargetPath`），先写临时文件再原子替换
- **原生文件夹监控（`src/folder_watch.rs`）**：`notify`（`ReadDirectoryChangesW`）监控配置目录，过滤 `.tmp` / `.crdownload` / `.part` / `.opdownload` / `.syncthing.*` / `~$*`，4秒窗口防抖去重，新增文件写入历史（`kind="folder"`）并弹出卡片
- **系统托盘（`src/tray.rs`）**：复用 `assets/app_icon.ico` / `assets/app_icon_hidden.ico`，无控制台黑框（`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`）

### 事件驱动与常驻能力（Phase 2）
- **剪贴板事件监听（`src/clipboard_watch.rs` + `src/msg_window.rs`）**：
  - 后台线程创建隐藏 message-only 窗口，`AddClipboardFormatListener` 监听 `WM_CLIPBOARDUPDATE`（纯事件驱动，不轮询），经 channel 投递给主线程现有 `poll_timer`（250ms）统一处理
  - 去重：忽略空文本与连续相同文本；复用 `ClipDisplayMs` / `ClipSoundEnabled` 弹出 MD3 卡片并写入历史 `kind="clip"`（预览为单行截断，`Full` 保留完整正文）
  - 历史窗口点击复制正文后，程序自己写入的剪贴板会被识别并抑制，不会重复记录
- **WinRT 通知监听（`src/notif_watch.rs`）**：
  - 后台线程使用 `UI_Notifications_Management::UserNotificationListener`，`NotificationChanged` 事件回传 channel 交由主线程处理
  - 启动时先读取现有通知列表并记为已见，只对之后新增的通知弹卡片；复用 `WatchedApps` 大小写不敏感子串过滤（列表为空则不过滤）
  - 复用 `NotifDisplayMs`、`NotifSoundEnabled` / `NotifSoundFile`（相对路径按程序目录解析的 `.wav`，缺失时回退系统默认提示音）；正文超过360字符截断加 `...`；写入历史 `kind="notif"`、`Source` 为应用名
- **按需历史窗口（`ui/history.slint`，在 `build.rs` 中一并编译）**：
  - 严格保持**无启动预热**：仅在第一次点击托盘「通知历史」时创建窗口并读取 `history.items()`（默认上限50条）；关闭窗口（原生标题栏关闭或窗口内关闭按钮）后由 `poll_timer` 释放引用并销毁窗口
  - 卡片显示类型 / 来源 / 时间 / 标题 / 摘要；点击剪贴板或通知条目复制完整正文，点击文件夹条目用 `explorer.exe /select,"<path>"` 定位文件
- **scrcpy 秒显秒隐与全局热键（`src/scrcpy.rs`）**：
  - `EnumWindows` 识别 `scrcpy.exe` 顶层窗口（兜底匹配 `SDL_app` 类名），用 `ShowWindow` / `SetForegroundWindow` 隐藏或恢复，不结束进程、不断开投屏
  - 隐藏消息窗口 + `RegisterHotKey` 绑定 `ToggleHotkey`（默认 `Alt+.`，支持 `Alt/Ctrl/Shift/Win` + 单个按键或 `F1`–`F24`、`.`、Space 等），`WM_HOTKEY` 经 channel 触发切换
  - 隐藏态通过 `TrayIcon::set_icon` 将托盘图标切换为 `assets/app_icon_hidden.ico`，恢复后切回 `assets/app_icon.ico`；已接入托盘「显示 / 隐藏投屏」
- **Syncthing 轻量化托管（`src/syncthing.rs`，替代 SyncTrayzor 外壳）**：
  - **不重写 Syncthing 协议**：只静默拉起 / 关闭用户本地现有的 `syncthing.exe`
  - 启动参数固定为 `--no-browser --no-console`，附带 `CREATE_NO_WINDOW` 避免黑框闪烁；不新建、不改写配置，沿用用户原有配置目录与设备配对（默认 `%LOCALAPPDATA%\Syncthing`；若检测到 SyncTrayzor 等非默认目录的 `config.xml`，自动用 `--home=<dir>` 指向原目录）
  - 托盘新增 `Syncthing ▸` 子菜单：「启动 / 停止 Syncthing」「打开 Syncthing 控制台」（默认浏览器打开 `SyncthingWebUrl`，默认 `http://127.0.0.1:8384`）
  - 退出时优先读取 `config.xml` 中的 `<apikey>` 调用本地 REST API `/rest/system/shutdown` 优雅关闭由本程序拉起的子进程，超时再强制结束；`AutoStartSyncthing` 默认 `false`
- **`Sunshine ▸` 增强（`src/sunshine.rs`）**：
  - 新增 `SunshineService` 状态探测（`QueryServiceStatusEx`，普通权限即可），子菜单首项实时显示「Sunshine 服务：运行中 / 已停止 / 已暂停 / 切换中 / 未安装 / 未知」，每2秒刷新一次
  - 保持「打开 Web 控制台 (`https://localhost:47990`)」与「启动 / 停止 / 重启 Sunshine 服务」；仅点击服务控制时通过 `ShellExecuteW("runas")` 触发一次 UAC 提权，主程序不常驻管理员权限
- **通知卡片交互增强（`src/toast.rs` + `ui/toast.slint`，纯 Slint 原生实现）**：
  - **sonner 式多卡片堆叠**：多条通知同时存在时默认层叠缩进（最新卡片在最前，较早卡片按深度错位并微缩、露出边缘），最多显示 `MaxStackedToasts` 条；鼠标悬停在卡片区域时平滑展开为竖向列表并**暂停所有卡片的自动消失计时**，移开后短暂宽限再收拢并恢复倒计时；关闭 / 超时自动销毁对应窗口
  - **floating-ui 式贴边防裁切**：每次显示新卡片前读取鼠标所在显示器（退回主屏）的可用工作区（`MonitorFromPoint` + `GetMonitorInfoW(rcWork)`，失败时退回 `SPI_GETWORKAREA`），按窗口 DPI 缩放换算后把卡片坐标钳制在工作区内（支持多屏与负坐标），避免被任务栏或屏幕边缘裁切；这套 `screen_work_area()` 可被后续悬浮胶囊直接复用

### 新增配置字段
| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `HistoryMaxItems` | `50` | 历史记录上限（无启动预热） |
| `SyncthingExePath` | `""` | 本地 `syncthing.exe` 路径；留空按程序目录 → `PATH` → 常见安装位置自动查找 |
| `SyncthingWebUrl` | `"http://127.0.0.1:8384"` | Syncthing Web 控制台地址 |
| `AutoStartSyncthing` | `false` | 启动时是否自动静默拉起本地 `syncthing.exe` |

### 构建与产物
- `.github/workflows/build-rust.yml` 在 `windows-latest` 上使用 `dtolnay/rust-toolchain@stable` 与 `Swatinem/rust-cache@v2` 执行 `cargo build --release`，Artifact 名称 `md3-notify-rust-windows-x64`
- 产物包含 `md3-notify.exe`、`app_icon.ico`、`app_icon_hidden.ico`，以及默认提示音 `pixel_warm_soft.wav`（存在时一并打包）
- `build.rs` 分别编译 `ui/toast.slint` 与 `ui/history.slint` 为独立 Rust 模块（`toast_ui` / `history_ui`）

## Phase 3 规划
- 5标签页 Slint 设置中心（含 KDE Connect 设备下拉懒加载、Syncthing 路径 / Web UI 地址 / 托管开关、通知音试听）
- 发送到手机（沿用 `DeviceId` / `DeviceLabel` 与 `SendSuccessMs`，零黑框）
- 定时关机倒计时悬浮胶囊（复用 `toast.rs` 的工作区探测与贴边钳制）
- 托盘展示 Syncthing 实时运行状态、Sunshine 服务不存在时禁用控制项并提示安装路径
- Inno Setup 打包切换（替换 PowerShell 安装脚本）
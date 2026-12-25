# md3-notify-rust（Phase 4 · MD3E 确定性换皮）

轻量原生 Windows Material Design 3 通知工具：**纯原生 Rust + Slint 1.19.1 + windows-rs（无 WebView2，不使用 Tauri / Electron / Qt）**，单 bin 结构，目标常驻内存10–35MB。

该分支（`feat/rust-rewrite`）为 Rust 重写线；`main` 上的 PowerShell 脚本、`README.md`、`README.en.md`、`screenshots/` 与 `installer.iss` 保持原样不动。

## Phase 4 实机首测修复（2026-12-25）

- **标签页布局（`ui/components/tabs.slint`）**：标签栏占满宽度并用 `HorizontalLayout` 等分排列，每个标签内部独立水平居中，修复标题全部重叠在左上角；Primary 指示条按当前标签内容宽度居中跟随
- **设置窗口滚动与行高（`ui/settings.slint`）**：
  - 标签页内容放入 `ScrollView`，设置 `content-width: self.visible-width`、`content-height: tab-content.preferred-height`（`viewport-height` 在 Slint 1.19 的非弃用别名即 `content-height`），底部操作栏固定在窗口底部
  - `SettingRow` 保持 `min-height: 56px` 并加 10px 上下内边距，副文案换行时自动撑高，不再压到分隔线
  - 输入框 / 下拉框显式布局尺寸，修复右侧控件空灰问题
- **通知卡片高度与堆叠（`ui/toast.slint`、`src/toast.rs`）**：
  - 卡片高度由内容行 `preferred-height` 自动撑开（最小 68px、上下 padding 24px），两行正文不再穿透下边框；窗口固定 104px 高，底部停靠时卡片在窗口内底对齐
  - 堆叠统一以 360px 基准宽绕中心缩放（depth0=1.0、depth1=0.94、depth2=0.88…），最新卡片在最上层且更宽，后卡仅整齐露边
- **scrcpy 自动启动（`src/scrcpy.rs`）**：未找到运行中窗口时按 `ScrcpyExePath` → 程序目录 `scrcpy\scrcpy.exe` → `PATH` → 常见目录查找 `scrcpy.exe`，用 `ScrcpyArgs`（含 `ScrcpySerial`）+ `CREATE_NO_WINDOW` 自动拉起并提示「正在启动投屏」；找不到时提示在设置中指定 `ScrcpyExePath`
- **Syncthing 查找与错误提示（`src/syncthing.rs`、`src/main.rs`）**：增加 `%LOCALAPPDATA%\Programs\SyncTrayzor`、`%APPDATA%\SyncTrayzor` 等常见路径；启动失败/未找到时弹出明确错误卡片；点击「打开 Syncthing 控制台」时若未运行会先尝试拉起并等待 Web 端口就绪，失败直接报错，不再让浏览器显示 `ERR_CONNECTION_REFUSED`
- **托盘结构（`src/tray.rs`）**：`Syncthing ▸` 与 `Sunshine ▸` 收进同一一级子菜单 `外部工具 ▸`，后续第三方工具统一放这里
- **内存收口（`src/theme.rs`）**：设置/历史窗口销毁及通知卡片全部收空后调用 `SetProcessWorkingSetSize(GetCurrentProcess(), -1, -1)` 回收冷工作集
- **悬浮窗体验（`src/theme.rs`、`src/toast.rs`、`src/shutdown.rs`）**：Toast 与倒计时胶囊显示后设置 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` 并移除 `WS_EX_APPWINDOW`，通过 `SetWindowPos(SWP_FRAMECHANGED \| SWP_NOMOVE \| SWP_NOSIZE \| SWP_NOZORDER \| SWP_NOACTIVATE)` 生效，不进入任务栏 / Alt+Tab，也不抢输入焦点
- **可执行文件图标（`build.rs`）**：Windows 构建时通过 `embed-resource` 将 `assets/app_icon.ico` 编译进 `md3-notify.exe` 图标资源，任务管理器、Argus 及设置/历史窗口任务栏显示蓝色铃铛图标
- **托盘左键（`src/tray.rs`、`src/main.rs`）**：`with_menu_on_left_click(false)` 关闭左键弹菜单，监听 `TrayIconEvent::Click(Left, Up)` 直接切换投屏，右键仍弹出托盘菜单
- **彻底隐藏任务栏按钮（`src/theme.rs`）**：Toast / 关机胶囊显示后按 `SW_HIDE` → 改 `GWL_EXSTYLE`（`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`，移除 `WS_EX_APPWINDOW`）→ COM `ITaskbarList::HrInit()+DeleteTab(hwnd)` → `SetWindowPos` → `SW_SHOWNOACTIVATE` 重新显示
- **通知竖向等距排列（`ui/toast.slint`、`src/toast.rs`）**：取消缩放重叠，固定360px卡片宽、竖向等距排列，悬停暂停倒计时；窗口高度严格等于卡片 `preferred-height` + 上下各15px阴影边距，统一图标/文本内边距布局
- **历史窗口（`ui/history.slint`、`src/main.rs`、`src/config.rs`）**：移除内容区关闭按钮，修复搜索栏图标与占位文字对齐；列表项严格3列（图标 / 弹性文本列 / 右侧固定32px Copy 按钮）；新增 `HistoryWindowX/Y/W/H` 记住窗口位置与大小，下次打开恢复并钳制在工作区内
- **PixPin 临时文件（`src/folder_watch.rs`）**：忽略「媒体/文档后缀 + `.` + 4–10位字母数字随机后缀」临时文件（如 `foo.png.RSqJxM`），并在事件后延迟250ms确认文件仍存在再入库弹窗
- **输入框细节（`ui/components/text_field.slint`）**：单行 `TextInput` 高度40px 且垂直居中、左右内边距12px、默认 1px `outline-variant` 边框，聚焦2px primary
- **任务栏隐藏终极方案（`src/theme.rs`）**：启动时创建不可见零尺寸 `WS_POPUP` owner 窗口（`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`），Toast / 关机胶囊显示时绑定 `GWLP_HWNDPARENT` 并确保 `CoInitializeEx(COINIT_APARTMENTTHREADED)`（接受 `S_OK`/`S_FALSE`/`RPC_E_CHANGED_MODE`）后执行 `ITaskbarList::DeleteTab`，配合 `SW_HIDE → SetWindowPos → SW_SHOWNOACTIVATE`
- **通知卡片动作（`src/toast.rs`、`src/main.rs`、`src/scrcpy.rs`）**：保留 `kind/target_path/full_text/source`；`folder` 点击 `explorer.exe /select`（文件移动则打开父目录），`clip` 点击写入剪贴板并抑制自触发通知，`notif` 点击优先唤起来源应用（如 Telegram）或已有 scrcpy 窗口；右上角 `×` 仅关闭卡片不执行动作
- **历史窗口布局对齐（`ui/history.slint`）**：搜索图标（左16px）与 TextInput 同处一个居中 `HorizontalLayout`；ListView 内容宽度锁定视口宽度，每条根容器 `width: 100%`，严格3列（40px 图标 / 弹性左对齐文本列 / 紧贴右边线的36px Copy 按钮）
- **标签页/设置页居中（`ui/components/tabs.slint`、`text_field.slint`）**：使用 `cross-axis-alignment: center` 修正 Slint 中 `alignment` 仅控制主轴的问题；标签图标+文字同一居中 `HorizontalLayout { spacing: 6px }`；输入框文本/占位符均 `horizontal-alignment: left` + `vertical-alignment: center`
- **托盘分组（`src/tray.rs`、`src/main.rs`）**：`投屏 ▸`（显示/隐藏、重新启动）、`通知 ▸`（通知历史、清空通知历史）、`外部工具 ▸`（Syncthing / Sunshine）、`系统 ▸`（设置、开机自启勾选读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`、打开安装/配置目录、打开配置文件、重启程序、定时关机、退出）

### Slint 渲染后端说明

- 当前 `Cargo.toml` 使用 Slint 默认 features，实际同时编入 **femtovg（OpenGL，默认渲染器）与 software**，**未编入 skia**（`cargo tree --target x86_64-pc-windows-gnu -e features` 可核对）
- 运行时切换软件渲染（无需改包，省 GPU 驱动常驻内存）：设置环境变量 `SLINT_BACKEND=software`（或 `sw`）；软件渲染/RDP 会话下 `src/theme.rs` 会自动关闭 `drop-shadow`
- 仅编入软件渲染的精简 Cargo feature 方案（构建期去掉 femtovg/OpenGL，进一步减小体积与 GPU 驱动依赖）：
  ```toml
  slint = { version = "1.19.1", default-features = false, features = ["std", "backend-winit", "renderer-software", "compat-1-2", "raw-window-handle-06"] }
  ```

## Phase 4：全量 MD3E 确定性换皮

- **精确 Token（`ui/theme/tokens.slint`）**：MD3E Light/Dark 配色（含成功/错误扩展色）、10项 ShapeScale + 语义圆角、15项 TypeScale（含 Emphasized）、7项 Spacing、StateLayer 透明度、L1–L5 单层 Elevation 公式与阴影色、FocusRing 参数、Motion 时长与曲线说明
- **共享组件（`ui/components/`）**：
  - 新增 `typography.slint`（`MdText` + 15 个字阶组件）、`icon.slint`（`MdIcon` 24px 图标集）、`state_layer.slint`（StateLayer + FocusScope）、`focus_ring.slint`（仅 `keyboard-focus-mode && active` 显示 3px `Theme.secondary` 无填充）、`progress.slint`（线性不确定进度条）
  - 重写 `button.slint`（S/XS/M、Filled/Tonal/Outlined/Text/Elevated、Connected ButtonGroup、IconButton）、`card.slint`、`switch.slint`、`tabs.slint`、`text_field.slint`、`text_area.slint`、`select.slint`
  - 禁用已废弃 M3 语义（无 SegmentedButton / NavigationDrawer / 无限旋转圆环），无冗余文字角标，统一左侧图标
- **系统字体与深浅主题（`src/theme.rs`）**：
  - 读取 `HKCU\Control Panel\Desktop\WindowMetrics\MessageFont`（REG_BINARY / LOGFONTW，字节偏移 28..92 为 UTF-16LE `lfFaceName`，遇 `\0` 截断）注入 `Theme.font-family`，失败/为空回退 `Segoe UI`；`noMeiryoUI` 改字体重启后全界面跟随
  - 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`（0=Dark / 1=Light / 失败 Light）注入 `Theme.dark`，主循环每2秒热更新主题
  - 软件渲染（`SLINT_BACKEND` 含 software/-sw/sw、RDP 会话）自动将 `Theme.enable-shadows = false`
- **键盘焦点模式**：`Theme.keyboard-focus-mode` 全局默认 `false`；非修饰键 KeyPress 置 `true`，鼠标/触控按下置 `false`；FocusRing 仅在键盘模式且控件聚焦时显示
- **独立窗口 DWM 圆角（`src/theme.rs` `apply_dwm_round_corners`）**：通过 `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)` 为按需创建的 history / settings 窗口启用 Win11 原生圆角，不在 Slint 根布局画假透明留白
- **业务页面重写**：
  - `ui/toast.slint`：360x80 视觉卡 + 15px 阴影留白 = 390x110 窗口（覆盖 hover 态 L3 10.6+3.5=14.1px 阴影外扩）；pad 12/16、gap 12、radius 12、L2 hover L3；36x36 图标容器、title-small 单行、body-small 最多2行；成功/错误色调卡片
  - `ui/history.slint`：MD3E 搜索框 + 3-slot 分组列表（56/72/88）、外角 12 / 内角 4（hover/focus 过渡 12）、右侧仅 32x32 Copy IconButton；示例折叠保留完整正文操作
  - `ui/settings.slint`：5标签页 MD3E 布局（pad 20、tabs 48、内容上距 16、设置行 min-h 56 + 1px 分隔线、分组 outlined card）
  - `ui/shutdown_pill.slint`：固定高40、radius 9999、pad 0 12 0 16、gap 8、表面容器高 + 1px outline-variant + L2、图标18（预警 tertiary）、等宽 label-large、28x28 取消 IconButton
- **默认视觉配置**：`TopOffsetPx=16`、`EdgeOffsetPx=16`、`CornerRadius=12`、`ToastGapPx=8`、`ShadowMarginPx=12`

## Phase 3 新增

### 共享主题与组件（`ui/theme/`、`ui/components/`）
- `ui/theme/tokens.slint`：集中定义 MD3 颜色、ShapeScale 圆角、间距、字阶、StateLayer 透明度、动效时长等 token
- `ui/components/`：`button.slint`、`card.slint`、`text_field.slint`、`text_area.slint`、`switch.slint`、`tabs.slint`、`select.slint`，供设置窗口 / 历史窗口 / 通知卡片 / 关机胶囊复用；后续替换精确 MD3E 数值只需改 `tokens.slint`
- `build.rs` 一并编译 `ui/toast.slint`、`ui/history.slint`、`ui/settings.slint`、`ui/shutdown_pill.slint`

### 5标签页 MD3 设置窗口（`ui/settings.slint`、`src/settings.rs`）
- **按需创建、关闭销毁**：仅在点击托盘「设置」时创建窗口，启动不预热；原生标题栏关闭或「取消 / 保存」后由主循环释放窗口引用
- 5个标签页：
  - `投屏`：主设备序列号、自动投屏、息屏 / 常亮 / 关屏幕、置顶、无边框、全屏、禁屏保、显示点按、窗口高度 / 标题、scrcpy 路径、全局热键
  - `画质与控制`：编码 / 音频 / 鼠标键盘等开关、最大尺寸、最大帧率、`--video-bit-rate`（提示如 `15M`）、`--render-driver` 下拉、编码器 / 音频源 / 方向 / 键鼠模式 / 快捷键修饰、扩展参数
  - `通知卡片`：卡片位置、圆角、偏移、`剪贴板通知停留 (ms)`、`其它通知停留 (ms)`、最大堆叠数、卡片间距、`历史记录上限 (HistoryMaxItems)`（默认50）、`其它通知播放提示音`、剪贴板提示音与提示音文件
  - `应用与跳转`：监听应用列表、SyncTrayzor 文件夹、Telegram 路径、Syncthing 路径 / Web 地址 / 自启开关
  - `KDE Connect`：设备下拉、DeviceId / 设备显示名、发送成功卡片时长；**设备下拉只在切换到本页时异步懒加载**（后台线程调用 `kdeconnect-cli`，UTF-8 + `CREATE_NO_WINDOW`，兼容 Store 版 `WindowsApps` 路径），支持手动刷新
- 底部按钮：**取消**（不保存并关闭）、**应用**（保存并立即生效，不关窗）、**保存**（保存并关闭）
- 「应用 / 保存」热更新卡片栈、历史上限、Syncthing 路径与 Web 地址；全局热键与监听应用列表提示下次启动生效

### 零黑框「发送到手机」（`src/send_to_phone.rs`）
- 原生 Rust 调用 `kdeconnect-cli`（`CREATE_NO_WINDOW` + UTF-8 管道），替代会闪黑框的 `.bat`
- 命令行模式：`md3-notify.exe --send <file>`（兼容 `--send=<file>` 与多文件），供右键「发送到 → 发送到手机」快捷方式调用；单设备自动选择并回写 `DeviceId` / `DeviceLabel`，多设备需先在设置中选择
- 发送成功弹出 MD3 绿色卡片（停留 `SendSuccessMs`）并自动退出；失败弹出错误卡片；不常驻托盘、不重复启动实例
- 查找 `kdeconnect-cli` 顺序：`PATH` → `%LOCALAPPDATA%\Microsoft\WindowsApps` → `Programs` / `Program Files` 常见路径

### 定时关机与倒计时悬浮胶囊（`src/shutdown.rs`、`ui/shutdown_pill.slint`）
- 托盘 `系统 ▸` 加入 `定时关机 ▸` 子菜单：1 / 5 / 15 / 30 分钟、1 / 2 小时、立即关机（原生确认框）、取消关机；菜单标题同步显示实时剩余时间
- 启动后显示无边框置顶的可拖动悬浮胶囊（含「取消」按钮，位置钳制在当前显示器工作区）；最后60秒弹出一次提醒卡片
- 倒计时由本程序管理，到期以 `CREATE_NO_WINDOW` 调用 `shutdown.exe /s /t 0`；应用退出 / 重启 / 取消时销毁胶囊与计时器，不遗留系统关机计划

### Rust 专用安装脚本（`installer.rust.iss`）
- 独立的 Inno Setup 6 配置，不修改 `main` 的 `installer.iss`
- 升级前 `taskkill /F` 结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`（`SW_HIDE`）
- 自动创建 `发送到 → 发送到手机.lnk`（指向 `md3-notify.exe --send`），卸载时清理
- 安装目录沿用 `{localappdata}\MD3Notify`，可直接复用已有 `md3_config.json`

## Phase 1 + Phase 2 已包含

### 基础能力（Phase 1）
- **零 WebView 原生弹窗**：`ui/toast.slint` 无边框、置顶、透明背景的 Material Design 3 圆角通知卡片，支持点击关闭与定时隐藏
- **配置兼容（`src/config.rs`）**：兼容现有 `md3_config.json` 的所有字段，使用 `#[serde(default, rename_all = "PascalCase")]` + `#[serde(flatten)]` 保留原有 `_说明_*` 注释键及扩展字段
- **历史记录轻量化（`src/history.rs`）**：读写同目录 `notify_history.json`，**无启动预热**，默认上限 **50条**（`HistoryMaxItems`），字段同构（`Time / Kind / Source / Title / Body / Full / TargetPath`），先写临时文件再原子替换
- **原生文件夹监控（`src/folder_watch.rs`）**：`notify`（`ReadDirectoryChangesW`）监控配置目录，过滤 `.tmp` / `.crdownload` / `.part` / `.opdownload` / `.syncthing.*` / `~$*`，4秒窗口防抖去重，新增文件写入历史（`kind="folder"`）并弹出卡片
- **系统托盘（`src/tray.rs`）**：复用 `assets/app_icon.ico` / `assets/app_icon_hidden.ico`，无控制台黑框

### 事件驱动与常驻能力（Phase 2）
- **剪贴板事件监听（`src/clipboard_watch.rs` + `src/msg_window.rs`）**：
  - 隐藏消息窗口 + `AddClipboardFormatListener` 监听 `WM_CLIPBOARDUPDATE`（事件驱动，不轮询），经 channel 交由主线程 `poll_timer` 处理
  - 去重：忽略空文本与连续相同文本；复用 `ClipDisplayMs` / `ClipSoundEnabled` 弹出卡片并写入历史 `kind="clip"`（预览单行截断，`Full` 保留完整正文）
- **WinRT 通知监听（`src/notif_watch.rs`）**：
  - 后台线程使用 `UI_Notifications_Management::UserNotificationListener`，`NotificationChanged` 事件经 channel 交由主线程
  - 启动时记录现有通知为已见，只对之后新增的通知弹卡片；复用 `WatchedApps` 大小写不敏感过滤（为空不过滤）
  - 复用 `NotifDisplayMs`、`NotifSoundEnabled` / `NotifSoundFile`（相对路径按程序目录解析，缺失回退系统默认提示音）；写入历史 `kind="notif"`
- **按需历史窗口（`ui/history.slint`）**：
  - 仅在第一次点击托盘「通知历史」时创建窗口并读取 `history.items()`；关闭后由 `poll_timer` 释放引用
  - 卡片显示类型 / 来源 / 时间 / 摘要；点击剪贴板或通知条目复制正文，点击文件夹条目用 `explorer.exe /select,"<path>"` 定位文件
- **scrcpy 秒显秒隐与全局热键（`src/scrcpy.rs`）**：
  - `EnumWindows` 识别 `scrcpy.exe` 顶层窗口，用 `ShowWindow` / `SetForegroundWindow` 切换显隐（不断开投屏）
  - 隐藏消息窗口 + `RegisterHotKey` 绑定 `ToggleHotkey`（默认 `Alt+.`），经 channel 触发切换
  - 隐藏态通过 `TrayIcon::set_icon` 切换 `assets/app_icon_hidden.ico`，恢复后切回 `assets/app_icon.ico`
- **Syncthing 轻量化托管（`src/syncthing.rs`）**：
  - 不重写 Syncthing 协议，只静默拉起 / 关闭本地现有 `syncthing.exe`：`--no-browser --no-console` + `CREATE_NO_WINDOW`
  - 沿用用户原有配置目录与设备配对（默认 `%LOCALAPPDATA%\Syncthing`；检测到 SyncTrayzor 等非默认目录时自动 `--home=<dir>`）
  - 托盘 `外部工具 ▸ Syncthing ▸` 子菜单：「启动 / 停止 Syncthing」「打开 Syncthing 控制台」（默认浏览器打开 `SyncthingWebUrl`）
  - 退出时优先调用本地 REST API `/rest/system/shutdown` 优雅关闭子进程，超时再强制结束
- **`外部工具 ▸ Sunshine ▸` 增强（`src/sunshine.rs`）**：
  - 服务状态探测（`QueryServiceStatusEx`，普通权限），菜单首项显示「运行中 / 已停止 / 已暂停 / 切换中 / 未安装 / 未知」，每2秒刷新
  - 仅点击服务控制时通过 `ShellExecuteW("runas")` 提权，主程序不常驻管理员权限
- **通知卡片交互增强（`src/toast.rs` + `ui/toast.slint`，纯 Slint 原生）**：
  - **sonner 式多卡片堆叠**：多条通知层叠缩进，悬停时平滑展开为竖向列表并暂停自动消失计时，移开后收拢恢复计时
  - **floating-ui 式贴边防裁切**：每次显示前读取目标显示器可用工作区（`MonitorFromPoint` + `GetMonitorInfoW(rcWork)`，回退 `SPI_GETWORKAREA`），按 DPI 缩放钳制坐标，多屏 / 负坐标 / 任务栏均不裁切

## 配置字段

Phase 3 / Phase 4 未新增配置字段，复用现有 `AppConfig` 全部字段（Phase 4 仅更新下述视觉默认值：`TopOffsetPx=16`、`EdgeOffsetPx=16`、`CornerRadius=12`、`ToastGapPx=8`、`ShadowMarginPx=12`）。Phase 2 新增字段：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `HistoryMaxItems` | `50` | 历史记录上限（无启动预热） |
| `SyncthingExePath` | `""` | 本地 `syncthing.exe` 路径；留空按程序目录 → `PATH` → 常见安装位置自动查找 |
| `SyncthingWebUrl` | `"http://127.0.0.1:8384"` | Syncthing Web 控制台地址 |
| `AutoStartSyncthing` | `false` | 启动时是否自动静默拉起本地 `syncthing.exe` |

设置窗口还覆盖现有 `ToggleHotkey`、`ScrcpyArgs`、`ClipDisplayMs`、`NotifDisplayMs`、`SendSuccessMs`、`DeviceId`、`DeviceLabel`、`WatchedApps` 等字段。

## 构建与产物
- `.github/workflows/build-rust.yml` 在 `windows-latest` 上执行 `cargo build --release --locked || cargo build --release`，Artifact 名称 `md3-notify-rust-windows-x64`
- 产物包含 `md3-notify.exe`、`app_icon.ico`、`app_icon_hidden.ico`、`pixel_warm_soft.wav`
- 本地检查：`cargo check --target x86_64-pc-windows-gnu`（0警告）；完整链接由 windows-latest CI 完成
- 打包：将 release 的 `md3-notify.exe` 放到 `dist\` 后，用 Inno Setup 6 编译 `installer.rust.iss`

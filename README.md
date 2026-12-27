# MD3 Notify 2.1

简体中文 | [English](README.en.md)

**纯原生 Rust 重写的 Windows Material Design 3 通知、剪贴板、手机投屏与跨设备效率工具，遵循统一 MD3E 全局主题标准：默认云海蓝 + 13套浅一档内置主题色。**

MD3 Notify 2.0 不再基于 PowerShell 5.1 + WPF，而是使用 **Rust + Slint 1.19.1 + windows-rs** 从底层完整重写：单一原生可执行文件，不使用 WebView2、Tauri、Electron 或 Qt 运行时，启动快、常驻轻（目标常驻内存10–35MB），所有界面与系统能力直接调用 Windows 原生 API。

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)](#系统要求)
[![Rust](https://img.shields.io/badge/Rust-native-000000?logo=rust&logoColor=white)](#为什么用-rust-重写)
[![Slint](https://img.shields.io/badge/UI-Slint%201.19.1-2379F4)](#为什么用-rust-重写)
[![Material Design 3](https://img.shields.io/badge/Material-Design%203-6750A4)](#md3e-界面与通知卡片)
[![License](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/fantasy467/md3-notify-windows?label=release)](https://github.com/fantasy467/md3-notify-windows/releases)

> 推荐搭配 [Shizuku 版 KDE Connect（Android）](https://github.com/fantasy467/kdeconnect-android-shizuku) 使用：支持 Android 10+ 通过 Shizuku 后台同步剪贴板，并保留 KDE Connect 全部常规功能；电脑端使用[官方 Windows 版 KDE Connect](https://github.com/KDE/kdeconnect-kde)。

## 下载与安装

前往 [Releases](https://github.com/fantasy467/md3-notify-windows/releases) 下载最新安装包。自 2.0 起，每次公开发布固定提供**完整版**与**精简版**两个 Inno Setup `.exe` 安装包：

| 版本 | 安装包文件名 | 说明 |
| --- | --- | --- |
| 完整版 | `MD3Notify-Rust-Full-Setup-v2.5.0.exe` | 集成构建时最新官方 scrcpy（win64 便携版）与 Syncthing（windows-amd64），安装即用 |
| 精简版 | `MD3Notify-Rust-Slim-Setup-v2.5.0.exe` | 不附带第三方工具；程序自动查找本机已安装的 scrcpy / Syncthing，也可在设置中手动指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限，简体中文安装向导。
- 两版共用同一 AppId 与安装目录，可直接覆盖升级或相互切换；从完整版换装精简版时会自动清理内置的 `scrcpy\` 与 `syncthing.exe`。
- 覆盖升级前自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，并保留同目录已有的 `md3_config.json`、`notify_history.json` 等用户数据。
- 自动创建开始菜单快捷方式与资源管理器右键「发送到 → 发送到手机」。
- Release 附带 `SHA256SUMS.txt` 校验文件；完整版第三方许可见安装目录 `scrcpy\LICENSE.txt` 与 `licenses\Syncthing-LICENSE.txt`。

### 从 1.x PowerShell 版升级

- 1.x 为 PowerShell + WPF 旧架构，2.0 为完全独立的 Rust 程序。**建议先退出并卸载旧版 MD3 Notify，再安装 2.0**，避免旧脚本托盘与 2.0 托盘同时常驻。
- 配置文件保持兼容：`md3_config.json` 字段采用 `#[serde(default)]`，旧配置与 `_说明_*` 注释键可直接读取；`notify_history.json` 历史记录格式同构。
- 旧版 `.ps1`、`.vbs` 与字体文件不再需要，2.0 安装包只包含原生 `md3-notify.exe` 与运行所需图标、提示音、文档；完整版额外包含 scrcpy / Syncthing。

### 系统要求

- Windows 10 1809 及以上 / Windows 11（x64）
- 发送到手机需要安装 KDE Connect（`kdeconnect-cli`）
- 完整版已集成 scrcpy 与 Syncthing；精简版按需自备，不安装也不影响通知、剪贴板、历史、定时关机等功能

## 为什么用 Rust 重写

2.0 是一次彻底重写，不是对旧 PowerShell 脚本的继续打补丁：

- **零托管/Web 运行时**：没有 PowerShell 启动开销、WPF 渲染栈、WebView2、Electron、Tauri 或 Qt；发布产物只有一个原生 `md3-notify.exe`（约14MB）加图标/提示音资源。
- **事件驱动**：剪贴板使用隐藏消息窗口 + `AddClipboardFormatListener` 接收 `WM_CLIPBOARDUPDATE`；系统通知使用 WinRT `UserNotificationListener` 后台线程事件；文件夹监控使用 `ReadDirectoryChangesW`；全局热键使用 `RegisterHotKey`，不做高频轮询。
- **按需创建的原生窗口**：设置、通知历史、剪贴板编辑、关机胶囊均为原生 Slint 窗口，无启动预热；设置/历史/编辑窗口关闭后销毁并回收工作集，卡片全部收空后调用 `SetProcessWorkingSetSize(-1, -1)` 释放冷内存。
- **原生 Windows 集成**：窗口置顶、任务栏隐藏、`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` 无焦点浮层、`ITaskbarList::DeleteTab`、DWM 原生圆角、WinRT、COM 和 DirectWrite 均通过 `windows-rs` 直接调用；后台进程调用统一 `CREATE_NO_WINDOW`，不闪黑框。
- **原生 MD3E 视觉与动效**：颜色、圆角、间距、字阶、StateLayer、阴影与动画曲线全部集中在 `ui/theme/tokens.slint`；Slint 原生 `animate` 完成弹出、退出、指示条滑动、开关、Copy 勾选等过渡，单窗口承载通知栈，不逐帧移动多个顶层窗口。
- **字体与主题**：自动跟随 Windows 深浅色；可选跟随系统界面字体（兼容 noMeiryoUI），通过 DirectWrite GDI Interop 解析完整 `LOGFONTW` 的族名与实际字重。
- **可维护性**：Rust 单 bin + 独立模块（`clipboard_watch` / `notif_watch` / `folder_watch` / `scrcpy` / `send_to_phone` / `syncthing` / `sunshine` / `shutdown` / `system_font` 等），Slint 组件位于 `ui/components/`，完整开发记录见 [README.rust.md](README.rust.md)。

## 功能特性

### MD3E 界面与通知卡片

- **纯白无框悬浮卡片**：Light 模式卡片纯白 `#FFFFFF`、深色 `#211F26`，无外框、无分隔线，只有单层极轻阴影；卡片宽度基准 `360px`，高度随标题与最多 2 行正文自适应。
- **单窗口通知栈**：所有活动卡片由同一个透明无边框顶层窗口承载，竖向等距排列（间距 `8px`）；新卡片弹出 `opacity + y`，退出 `opacity + x`，旧卡片让位均由 Slint 原生动画完成，不逐帧 `SetWindowPos`。
- **悬停交互**：鼠标悬停卡片区域暂停自动消失倒计时，阴影平滑过渡到悬停档，右上角 `×` 渐显；移开后恢复计时。
- **同类状态原地替换**：支持 `replace_key` 的卡片（如投屏显示/隐藏、发送中→成功/失败）在同一张卡片内平滑过渡，不连续堆叠刷屏。
- **点击动作**：`folder` 卡片用 `explorer.exe /select` 打开并选中文件（文件移动则打开所在目录）；`clip` 卡片将完整正文写回剪贴板并抑制自身重复通知；`notif` 卡片优先唤起来源应用或已有投屏窗口；右上角 `×` 仅关闭卡片。
- **绝不进任务栏 / Alt+Tab**：通知卡片与关机胶囊绑定不可见 owner 窗口，设置 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`，配合 `ITaskbarList::DeleteTab` 与 `SW_SHOWNOACTIVATE`，不抢输入焦点。
- **贴边防裁切**：每次显示前读取目标显示器 `rcWork` 工作区并按 DPI 钳制位置，多屏、负坐标、任务栏存在时均不被裁切。
- **提示音**：内置 `pixel_warm_soft.wav`；其它通知与剪贴板提示音独立开关，可自定义 `.wav` 或使用系统默认音，托盘可一键静音。
- **深浅色自动切换**：读取 Windows `AppsUseLightTheme`，主循环定期同步浅色/深色主题。

### 通知来源与历史

- **剪贴板监听**：事件驱动监听系统剪贴板变化，自动忽略空文本与连续相同内容，弹出卡片并写入历史 `kind="clip"`；可设置暂停剪贴板通知。
- **WinRT 系统通知**：后台线程通过 `UserNotificationListener` 接收 Windows 通知中心新通知，支持按 `WatchedApps` 大小写不敏感匹配 `DisplayName` 与 `AppUserModelId`（内置 KDE Connect / Telegram / AyuGram / SyncTrayzor）；权限未授权或异常会弹提示并写入日志，不静默失败。
- **文件夹监控**：监控指定目录（可选包含子目录）新增文件；过滤 `.tmp` / `.crdownload` / `.part` / `.part` / `.syncthing.*` / `~$*`，并识别 PixPin 等「媒体后缀 + 随机临时后缀」文件（如 `foo.png.RSqJxM`），延迟250ms确认仍存在后再入库弹窗，避免截一张图弹两条通知。
- **通知开关**：托盘「通知」子菜单可实时切换「暂停剪贴板通知」「暂停其它通知」「静音提示音」，立即生效并写入配置，无需重启。
- **通知历史窗口**：按需创建，关闭即销毁；顶部搜索框整块可点击聚焦，点击空白或按 `Esc` 取消聚焦；列表严格 3 列（固定图标列 / 弹性文本列 / 贴右缘 Copy 图标按钮），支持按类型/来源/时间/摘要展示、点击复制正文、点击文件夹条目定位文件；记住上次位置与大小并钳制在工作区。
- **剪贴板编辑窗**：点击剪贴板卡片或历史条目打开；启动后预创建隐藏实例，再次打开可秒开并强制前台聚焦；支持多行编辑、`Ctrl+Enter` 保存并复制、`Esc` 取消、取消/保存并复制按钮、**保存为 TXT**（原生保存对话框），并记住窗口大小。
- **历史上限**：`HistoryMaxItems` 默认 `50`，可在设置中修改。

### scrcpy 手机投屏

- **多设备同时投屏**：按设备序列号（serial）维护独立 `scrcpy.exe` 实例表，启动第二台不会踢掉第一台；点击已运行设备则恢复/置顶该设备窗口；退出主程序时统一清理所有托管子进程。
- **指定设备启动**：托盘「投屏指定设备」子菜单后台异步执行 `adb devices -l`，列出当前 USB/无线设备与主力机标记；无设备时显示禁用占位项。
- **连接时自动投屏**：可按配置在检测到设备连接时自动拉起主力机投屏；托盘提供「连接时自动投屏」检查项，状态与配置同步。
- **秒显秒隐**：左键点击托盘图标或按全局热键（默认 `Alt+.`）通过 `EnumWindows + ShowWindow / SetForegroundWindow` 切换投屏窗口显隐，不断开 scrcpy 连接；隐藏时托盘图标切换为红色 `app_icon_hidden.ico`。
- **按设备记忆窗口位置**：持续采集各设备 scrcpy 窗口位置写入 `ScrcpyWindowPositions`，下次启动该设备自动传入 `--window-x/--window-y`，位置超出当前虚拟屏幕时回退默认居中。
- **稳健冷启动**：按 `ScrcpyExePath` → 程序目录 `scrcpy\scrcpy.exe` → `PATH` → 常见目录顺序查找；`ScrcpySerial` 非空时传入独立参数 `["-s", serial]`，`ScrcpyArgs` 正确拆分为独立参数，`current_dir` 设为 `scrcpy.exe` 目录；捕获 `stderr`，启动后3秒内非0退出立即弹出错误卡片并显示关键报错行。
- **可配置画质与控制**：设置页提供渲染驱动（`--render-driver`）下拉、`--video-bit-rate`（单位提示如 `15M`）、编码器/音频/最大尺寸/帧率/键鼠/窗口等常用参数；默认启动参数 `--turn-screen-off --keep-active --stay-awake --no-audio --no-clipboard-autosync --window-height=1080`。
- **完整版内置 scrcpy**：安装包内置最新官方 win64 便携版到 `{app}\scrcpy\`，包含 `scrcpy.exe`、`scrcpy-server`、`adb.exe` 与所需 DLL；精简版自动查找本机已有 scrcpy。

### MD3E 全局主题标准与 13 套配色

- **默认主题色「云海蓝（Cloud Blue）」**：替代旧版偏深紫，整体比标准 MD3 浅一档（Light primary Tone 48–52、primary-container Tone 92–94、页面底色 Tone 95–96），柔和通透。
- **13 套内置主题预设**：云海蓝、雾薰紫、莓果粉、珊瑚桃、琥珀杏、鼠尾草绿、薄荷青、雾天蓝、靛青蓝、丁香粉紫、抹茶橄榄、暖沙褐、极简黑白（纯无彩色 chroma = 0）；每套均定义 Light / Dark 的 primary、on-primary、primary-container、on-primary-container、页面背景与卡片色。
- **严格白卡极性**：Light 有卡片页使用主题浅底背景，卡片/输入框/分组行一律纯白 `#FFFFFF`；Dark 有卡片页使用主题 Dark bg 背景，卡片用主题 Dark card，悬浮层（Toast / 下拉菜单 / 关机胶囊）固定 `#2B2930`（极简黑白为 `#2A2A2D`）；零线框、零分隔线、静止卡片零阴影，悬浮层阴影 Light alpha 0.08 / Dark alpha 0.32。
- **设置页「外观与主题」**：上方「深浅模式」Connected ButtonGroup（跟随系统 / 浅色 / 深色）；下方「主题色」13枚圆形色块（28px，gap 8px，7列等宽铺满右侧宽度，第二行6枚与首行对齐），色块显示当前深浅模式对应的 primary 色值；选中态外扩2px显示2px primary 圆环 + 内部14px 对勾；悬停显示中文名称 Tooltip。
- **点击立即生效并持久化**：切换深浅模式或主题色立即全局热更新所有已打开窗口、Toast 与关机胶囊，并写入 `md3_config.json` 的 `ThemeMode` / `ThemePreset`，无需重启。

### 发送到手机（KDE Connect）

- 原生 Rust 调用 `kdeconnect-cli`（UTF-8 + `CREATE_NO_WINDOW`），完全替代会闪黑框的 `.bat`。
- 资源管理器右键任意文件 → 发送到 → 发送到手机，调用 `md3-notify.exe --send <file>`。
- 发送瞬间立即显示常驻 MD3E 形变加载卡片（文件名与大小），后台线程执行共享；完成后同一卡片原地过渡为绿色成功卡片或红色错误卡片，不伪造百分比。
- 设置页「KDE Connect」标签页的设备下拉**切换到该页时才异步懒加载**，兼容 Store 版 `WindowsApps` 路径；支持手动刷新、设备 ID / 显示名配置及发送卡片时长设置。

### 外部工具：Syncthing 独立设置页 / Sunshine

- **Syncthing 独立设置页**（设置窗口第 6 个标签页）：直连本地 Syncthing REST API，自动从 `config.xml` 读取 API Key 与监听地址（也支持手动填写 API Key 覆盖）；后台线程异步请求不阻塞 UI；实时显示运行状态（运行中 / 未启动 / 连接失败）与启动 / 停止 / 重启 / 刷新 / 打开 Web 管理页；支持展示并复制本机 Device ID；同步文件夹列表展示名称、Folder ID、路径、同步类型、实时状态（空闲 / 同步中 / 已暂停 / 异常）与已共享设备，支持立即重扫、暂停 / 恢复、编辑、移除（二次确认，仅移出配置、绝不删除磁盘文件）；添加 / 编辑文件夹可浏览选择本地目录、自动生成或修改 Folder ID、选择同步类型与要共享的已配对设备，默认勾选并套用「极速双向同步」预设（`sendreceive`、`fsWatcherEnabled=true`、`fsWatcherDelayS=1`、`ignoreDelete=false`、`versioning.type=""`），编辑已有文件夹还提供「一键应用极速双向同步」；设备列表实时显示在线 / 离线并支持新增 / 移除；待确认的设备配对请求与文件夹共享请求直接展示在页内，可一键接受（接受文件夹时选择本地保存路径并默认套用极速预设）或忽略。

- 托盘「外部工具」子菜单统一收纳第三方托管/联动工具：`Syncthing`、`Sunshine`。
- **Syncthing**：不重写同步协议，只静默拉起/关闭本地现有 `syncthing.exe`；启动参数 `--no-browser --no-console` + `CREATE_NO_WINDOW`，沿用用户原有 Syncthing 配置目录与设备配对；支持「启动 / 停止 Syncthing」「打开 Syncthing 控制台」，Web 控制台无法连接时先尝试拉起并等待端口就绪，失败弹出明确错误卡片；退出时优先 REST API 优雅关闭，超时再强制结束。
- 查找顺序：`SyncthingExePath` → 程序目录 `syncthing.exe` → `PATH` → `%LOCALAPPDATA%\Syncthing`、SyncTrayzor 常见安装位置等；完整版已内置 `syncthing.exe` 到程序目录。
- **Sunshine**：轻量探测 `SunshineService` 运行状态（运行中/已停止/已暂停/切换中/未安装/未知）；提供打开 Web 控制台、启动/停止/重启服务；仅点击服务控制时通过 `ShellExecuteW("runas")` 提权，主程序不常驻管理员权限。

### 定时关机与倒计时悬浮胶囊

- 托盘「定时关机」子菜单：1 / 5 / 15 / 30分钟、1 / 2小时、立即关机（带确认框）、取消关机。
- 启动后在主显示器工作区右下角显示无边框置顶、主题背景色的悬浮胶囊（全局鼠标穿透，不遮挡/不抢焦点），单行显示秒表图标与等宽倒计时，剩余不足5分钟图标切换为错误色；托盘菜单标题同步剩余时间，取消走托盘「定时关机 → 取消」，最后60秒弹出提醒卡片。
- 倒计时由主程序管理，到期以 `CREATE_NO_WINDOW` 调用 `shutdown.exe /s /t 0`；退出/重启/取消时清理计时器与胶囊，不遗留系统关机计划。

### 设置窗口

- 按需创建：仅点击托盘「设置...」时创建，关闭即销毁释放内存，绝不启动预热。
- 6个标签页：`投屏` / `画质与控制` / `通知卡片` / `应用与跳转` / `KDE Connect` / `Syncthing`，覆盖全部配置项；支持拖动窗口边缘缩放并记住窗口大小。
- 底部按钮：「取消」「应用」（保存并立即生效，不关窗）「保存」（保存并关闭）。
- 设置项包括：主设备序列号与 ADB 设备下拉/刷新、自动投屏、多设备开关、scrcpy/adb 路径、常用投屏参数、渲染驱动与码率提示、通知卡片停留与提示音、历史记录上限、`HistoryMaxItems`、监听应用列表、监控文件夹（支持原生文件夹选择框 + 多行自动增高路径编辑）、Telegram/SyncTrayzor 路径、KDE Connect 设备、Syncthing 独立页（路径 / 数据目录 / Web 地址 / API Key / 自启 / 文件夹与设备管理）、跟随系统界面字体、测试其它通知与测试发送文件动画等。
- 设置修改即时写回 `md3_config.json`；开机自启状态与托盘勾选双向同步（读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`）。

### 托盘菜单与全局体验

- 左键单击托盘图标直接切换投屏显隐；右键弹出分组菜单：
  - **投屏**：打开手机投屏、投屏指定设备、连接时自动投屏
  - **通知**：查看通知记录、清空通知历史、暂停剪贴板通知、暂停其它通知、静音提示音、测试其它通知、测试发送文件动画
  - **设置...**
  - **外部工具**：Syncthing、Sunshine
  - **定时关机**
  - **系统**：开机自启、打开安装/配置目录、打开配置文件、重启程序
  - **退出**
- 单实例运行；开机自启默认开启，程序启动时同步注册表；程序目录/配置目录可直接从托盘打开。
- 托盘与设置页共用同一套测试通知与测试发送动画逻辑，避免重复实现与样式不一致。
- 自定义窗口标题支持纯空格值并作为独立参数传给 scrcpy（留空使用 scrcpy 默认标题）。

### 跟随系统界面字体（兼容 noMeiryoUI）

- 设置 →「应用与跳转」→「界面与字体」→「跟随系统界面字体（兼容 noMeiryoUI）」，默认关闭，切换后立即保存并提示**重启应用生效**。
- 开启后启动时读取 `SystemParametersInfoW(SPI_GETNONCLIENTMETRICS).lfMessageFont` 完整 `LOGFONTW`，首选 DirectWrite 官方 `IDWriteGdiInterop::CreateFontFromLOGFONT` 解析 GDI 全名/含字重后缀名（如 `鸿蒙黑体 SemiBold` 或 `Microsoft YaHei UI Semibold`）；失败时才遍历系统字体集合比对 `FULL_NAME`、`WIN32_FAMILY_NAMES + WIN32_SUBFAMILY_NAMES` 与去除样式后缀的家族名。
- 同时解析族名与实际字重：优先注入 `en-US` 族名，`resolved_weight > 400` 时普通界面文本字重抬升到系统字重（`max(原MD3E字重, 系统字重)`）；图标为矢量 Path，不受影响。
- 每次启动覆盖写入 `md3_config.json` 同级 `system_font.log`，包含 `raw_logfont_face`、`raw_lf_weight`、`matched_en_us`、`matched_localized`、`resolved_family`、`resolved_weight`、`resolve_method`、`fallback_used`、`reason`、`font_source` 等字段，便于实机核对。

## 配置与数据文件

所有数据保存在 `md3-notify.exe` 所在目录（安装默认 `%LOCALAPPDATA%\MD3Notify`）：

| 文件 | 说明 |
| --- | --- |
| `md3_config.json` | 主配置文件；保留旧版字段与 `_说明_*` 注释键，缺失字段使用默认值 |
| `notify_history.json` | 通知/剪贴板/文件夹历史，默认最多50条 |
| `system_font.log` | 启动时系统字体解析诊断日志（每次启动覆盖一行） |
| `pixel_warm_soft.wav` | 默认提示音；可替换或配置自定义 `.wav` |

主要配置字段（完整字段以设置窗口和 `src/config.rs` 为准）：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `CardPosition` | `"BottomRight"` | 通知区域位置 |
| `ClipDisplayMs` | `1500` | 剪贴板卡片停留毫秒 |
| `NotifDisplayMs` | `3000` | 其它通知卡片停留毫秒 |
| `SendSuccessMs` | `2600` | 发送成功卡片停留毫秒 |
| `MaxStackedToasts` | `5` | 最大同时卡片数 |
| `HistoryMaxItems` | `50` | 通知历史上限 |
| `AutoStart` | `true` | 开机自启（同步 HKCU Run） |
| `AutoOpenScrcpy` | `true` | 连接时自动投屏 |
| `AllowMultiScrcpy` | `true` | 允许多台设备同时投屏 |
| `ScrcpySerial` | `""` | 主力机序列号 |
| `ScrcpyArgs` | `"--turn-screen-off --keep-active --stay-awake --no-audio --no-clipboard-autosync --window-height=1080"` | 投屏启动参数 |
| `ToggleHotkey` | `"Alt+."` | 显示/隐藏投屏全局热键，留空禁用 |
| `ScrcpyWindowPositions` | `{}` | 按设备序列号记忆的投屏窗口位置 |
| `WatchFoldersEnabled` | `true` | 启用文件夹监控 |
| `WatchFolders` | `[]` | 监控目录列表 |
| `WatchedApps` | `["KDE Connect","kdeconnect","AyuGram","Telegram","SyncTrayzor"]` | 接管系统通知的应用列表 |
| `SyncthingExePath` | `""` | 自定义 syncthing.exe 路径；留空自动查找 |
| `SyncthingWebUrl` | `"http://127.0.0.1:8384"` | Syncthing Web 控制台 / REST 地址；空或默认值时自动读取 `config.xml` 监听地址 |
| `SyncthingHomeDir` | `""` | 可选 `--home` 数据 / 配置目录；留空自动识别 `%LOCALAPPDATA%\Syncthing` 等 |
| `SyncthingApiKey` | `""` | 可选 REST API Key 覆盖；留空自动读取 `config.xml` 的 `<apikey>`（不写入日志） |
| `AutoStartSyncthing` | `false` | 启动时自动拉起 Syncthing |
| `FollowSystemFont` | `false` | 跟随系统界面字体（重启生效） |
| `ThemeMode` | `"system"` | 深浅模式：`system` / `light` / `dark` |
| `ThemePreset` | `"cloud_blue"` | 主题色预设 ID（13套内置，默认云海蓝） |
| `PauseClipboardNotifications` | `false` | 暂停剪贴板通知 |
| `PauseOtherNotifications` | `false` | 暂停其它通知 |
| `MuteNotificationSounds` | `false` | 静音提示音 |

## 构建与发布

- 开发/构建环境：Windows + Rust stable；`cargo build --release` 生成原生 `target\release\md3-notify.exe`。
- 交叉检查：`cargo check --offline --target x86_64-pc-windows-gnu`（保持0警告）。
- Rust UI 位于 `ui/`，主题 Token 与通用组件位于 `ui/theme/`、`ui/components/`；软件内全部图标使用官方 Material Symbols Rounded（M3E）矢量路径子集。Slint 默认仅编入 femtovg 以缩小体积；需要软件渲染（省 GPU 驱动常驻内存）时以 `cargo build --release --locked --no-default-features --features renderer-software` 构建。
- `.github/workflows/build-rust.yml`：每次推送到 `feat/rust-rewrite` / `main` 自动构建并上传 `md3-notify-rust-windows-x64` Artifact。
- `.github/workflows/release-installer.yml`：推送 `v*` 标签（版本需与 `Cargo.toml` 一致，如 `v2.5.0`）自动抓取最新官方 scrcpy win64 与 Syncthing windows-amd64，构建完整版与精简版安装包，静默安装冒烟测试，生成 `SHA256SUMS.txt` 并发布公开 GitHub Release；`workflow_dispatch` 仅做不发布的手动验证构建。
- 更详细的模块说明、修复记录与构建参数见 [README.rust.md](README.rust.md)。

## 卸载

在 Windows **设置 → 应用** 中卸载 **MD3 Notify (Rust)**（完整版显示为 `MD3 Notify (Rust) 完整版`，精简版显示为 `MD3 Notify (Rust) 精简版`）。用户配置 `md3_config.json` 与 `notify_history.json` 默认保留；如需彻底清理，可在卸载后手动删除 `%LOCALAPPDATA%\MD3Notify`。

## 常见问题

- **完整版和精简版怎么选？** 想开箱即用、希望自动集成最新 scrcpy 与 Syncthing 选完整版；已自行安装 scrcpy / Syncthing 或只需要通知、剪贴板、历史与定时关机，选精简版。
- **升级提示文件被占用？** 安装器会自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`；若仍被其他进程占用，可手动结束对应进程后重试。
- **旧版 PowerShell 托盘和 2.0 同时出现？** 请退出并卸载旧版 1.x。2.0 为独立 Rust 程序，配置与历史可直接复用。
- **投屏冷启动失败？** 确认 `ScrcpySerial` 正确或留空按默认设备；查看通知卡片中的 scrcpy stderr 关键报错，或检查设置中的 `ScrcpyExePath` / `AdbPath`；同时连接多台 ADB 设备时确保填写了主力机序列号或在托盘「投屏指定设备」中选择具体设备。
- **Syncthing 打不开控制台？** 确认完整版已安装或设置中指定了 `SyncthingExePath`；程序会先尝试启动并等待 Web 端口就绪，失败会弹出明确错误卡片。
- **开启跟随系统字体后没变化？** 该开关需重启应用生效；查看 `md3_config.json` 同级 `system_font.log` 中的 `config_follow_system_font`、`raw_logfont_face`、`resolved_family`、`resolved_weight` 与 `resolve_method`。
- **通知卡片为什么不在任务栏 / Alt+Tab 出现？** 设计如此：通知与关机胶囊属于无焦点工具浮层，避免抢占任务栏与输入焦点。

## License

MIT。完整版安装包内附带的 scrcpy 与 Syncthing 分别遵循其各自开源许可（见安装目录对应 `LICENSE.txt`）。

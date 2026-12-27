# MD3 Notify

简体中文 | [English](README.en.md)

**MD3 Notify 是一个常驻 Windows 托盘的原生效率工具：把系统通知、剪贴板、文件夹变化、手机通知与文件传送、scrcpy 手机投屏、Syncthing 管理、定时关机整合到统一、好用的 Material Design 3 界面里。**

它由纯原生 **Rust + Slint 1.19.1 + windows-rs** 编写，不使用 WebView2、Electron、Tauri 或 Qt。界面与系统能力直接调用 Windows 原生 API，单 exe 运行，轻量、启动快、无黑框。

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)](#系统要求)
[![Rust](https://img.shields.io/badge/Rust-native-000000?logo=rust&logoColor=white)](#技术特点)
[![Slint](https://img.shields.io/badge/UI-Slint%201.19.1-2379F4)](#技术特点)
[![License](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/fantasy467/md3-notify-windows?label=release)](https://github.com/fantasy467/md3-notify-windows/releases)

## 这个软件能干什么

如果你经常用 Windows 配合 Android 手机，MD3 Notify 能把下面这些零散需求放到一个托盘程序里完成：

| 需求 | MD3 Notify 的做法 |
| --- | --- |
| 系统通知太丑、错过就找不到 | 把指定应用（KDE Connect、Telegram、AyuGram、SyncTrayzor 及自定义应用）的 Windows 通知变成统一 MD3 风格卡片，支持历史记录、搜索和提示音 |
| 复制的内容想回头找 | 自动记录剪贴板历史；内置多行剪贴板编辑器，可保存并复制、另存 TXT，还可设为 Windows 默认 TXT 查看器/编辑器 |
| 截图/下载目录出现新文件不知道 | 监控多个文件夹（可选包含子目录），新增文件弹出卡片并写入历史 |
| 想在电脑上处理手机通知 | 接管 KDE Connect 推送的手机通知，完整显示长通知；未投屏时点击手机通知会自动开启投屏 |
| 需要同时控制多台手机 | 内置 scrcpy 投屏管理：多设备同时投屏、按设备记忆窗口位置、热键/托盘秒显秒隐、丰富画质与控制参数 |
| 想把电脑文件发到手机 | 在资源管理器右键「发送到 → 发送到手机」，立即显示发送中卡片，完成后原地切换成功/失败卡片 |
| 想直接用这软件管理 Syncthing | 内置独立 Syncthing 设置页：启停服务、增删改同步文件夹、应用「极速双向同步」预设、管理设备与待确认请求 |
| 定时关机不想看命令行 | 托盘一键定时（1/5/15/30 分钟、1/2 小时、立即关机），桌面右下角显示不抢焦点、鼠标可穿透的倒计时胶囊 |
| 想要统一好看的外观 | 13 套 MD3E 主题配色、浅色/深色自动跟随、通知字号可调、24 种提示音预设（含单/双音节原创音效） |

## 下载与安装

前往 [Releases](https://github.com/fantasy467/md3-notify-windows/releases) 下载最新安装包。每次公开发布提供 **Full 完整版** 与 **Slim 精简版** 两个 Inno Setup 安装包：

| 版本 | 安装包文件名 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.6.0.exe` | 集成构建时最新官方 scrcpy（win64 便携版）与 Syncthing（windows-amd64），安装即用 |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.6.0.exe` | 不附带第三方工具；自动查找本机 scrcpy / Syncthing，也可在设置里手动指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限，简体中文安装向导。
- 两个版本共用 AppId 与安装目录，可直接覆盖升级或互相切换；从完整版换装精简版时自动清理内置的 scrcpy 与 Syncthing。
- 覆盖升级会先结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，并保留 `md3_config.json`、`notify_history.json` 等用户数据。
- 自动创建开始菜单快捷方式与资源管理器右键「发送到 → 发送到手机」。
- Release 附带 `SHA256SUMS.txt` 校验文件。

### 系统要求

- Windows 10 1809 及以上 / Windows 11（x64）
- 手机通知与自定义应用通知接管需要 Windows 通知访问权限（在设置 → 系统与外观 → 通知监听与接管中申请）
- 手机通知、发送到手机与剪贴板同步需要安装 Windows 版 KDE Connect（`kdeconnect-cli`）
- 完整版已集成 scrcpy 与 Syncthing；精简版仅影响投屏与 Syncthing 内置工具，其它功能照常使用

### 从 1.x PowerShell 版或旧版升级

- 1.x 为 PowerShell + WPF 旧架构，2.x 为独立的原生 Rust 程序。从 1.x 升级建议先退出并卸载旧版，避免两个托盘同时运行。
- 配置文件保持兼容：`md3_config.json` 使用 `#[serde(default)]` 兼容旧字段和 `_说明_*` 注释键；`notify_history.json` 历史格式同构。
- 2.0 之后的小版本可以直接覆盖升级。

## 快速上手

1. 安装并启动 MD3 Notify，托盘出现图标即表示已运行（默认开机自启）。
2. 打开 **通知监听权限**：托盘右键 → 设置 → 左侧「系统与外观」→「通知监听与接管」→「重新申请」，按 Windows 提示允许通知访问。
3. 常用设置入口：托盘右键 →「设置...」。左侧导航已按功能分组：
   - **投屏与画面**：投屏、画质与音频、窗口与控制
   - **通知与系统**：通知卡片、系统与外观（含主题、字体、文件夹监控、应用监听、TXT 关联等）
   - **扩展服务**：KDE Connect、Syncthing
4. 想使用发文件到手机：在「KDE Connect」页选择默认设备并确认 `kdeconnect-cli` 已检测到，然后可在资源管理器右键文件使用「发送到手机」。
5. 想用本软件打开其它途径的 TXT：在「系统与外观 → 剪贴板与 TXT 文件 → Windows 默认 TXT 编辑器」点击「设为默认」，在弹出的 Windows 默认程序界面中选择 **MD3 Notify**（Windows 会要求确认一次）。

## 功能说明

### 通知卡片与提示音

- **统一的通知入口**：集中展示系统通知（WatchedApps）、剪贴板更新、文件夹新增文件、发送到手机进度/结果与预览测试卡片。
- **MD3E 卡片**：普通卡片使用当前主题的页面背景色（`Theme.page-bg`），成功/错误卡片保留绿/红状态色；无边框、圆角、轻阴影，支持调位置、宽度、间距、圆角、边缘偏移、顶部偏移、最多同时显示数、是否原地替换同类卡片、常驻卡片置底、禁用动画、通知字号（10–24px）。
- **固定槽位流畅动画**：通知栈固定 8 个常驻槽位，由 Rust 按真实时间逐帧缓动；新卡片从下方滑入、旧卡片平滑上推、退场先淡出；动画不移动 Win32 窗口。
- **透明区域真正点击穿透**：窗口空白区域不会挡住底层软件点击，鼠标移入卡片才恢复悬停/点击交互（悬停暂停倒计时，显示关闭按钮）。
- **长通知完整展示**：手机/系统通知标题最多 2 行、正文最多 12 行，正文截断放宽到 1200 字，日常手机通知基本可以完整阅读。
- **分来源通知管理**：在「通知卡片 → 来源开关、时长与音效」中，每一类来源都有独立开关、停留时长（单位：秒）和音效选择：
  - 手机通知（KDE Connect）
  - Telegram、AyuGram、SyncTrayzor
  - 剪贴板、文件夹监控、其它应用通知（默认）
  - 文件传送（发送到手机），另有「发送前立即显示进度卡片」「发送中卡片固定置底」
  - 全局「静音所有提示音」也在同一分组
- **24 种提示音预设**：默认提示音文件、6 个 Windows 系统提示音、6 个单音节原创提示音、6 个双音节原创提示音与静音；单/双音节均带自然衰减与尾音，选择预设时自动试听一次。
- **点击行为**：点击文件夹卡片可定位或打开文件；点击剪贴板卡片可按设置打开内置编辑器、仅复制或用默认 TXT 程序打开；点击 KDE Connect 手机通知时，已有投屏会恢复到前台，尚未投屏会自动启动 scrcpy 并打开投屏窗口；其它通知尝试唤起来源应用窗口。

### 剪贴板、通知历史与 TXT 编辑器

- **剪贴板监听**：事件驱动监听系统剪贴板变化，自动忽略空文本与连续重复内容；可独立开关与设置停留时长、音效。
- **通知历史窗口**：记录剪贴板、系统通知和文件夹事件，默认保留 50 条；支持搜索、查看/复制、点击剪贴板记录进入编辑器、点击文件记录定位文件；记住窗口位置与大小。
- **内置剪贴板编辑器**：支持多行编辑，`Ctrl+Enter` 保存并复制，`Esc` 关闭；可「保存为 TXT」；点击剪贴板卡片或历史记录可秒开并记住窗口大小。
- **Windows 默认 TXT 查看器/编辑器**：注册为 `.txt` 可选程序并打开系统默认程序界面，确认后可从资源管理器或任意软件双击 TXT 用本软件打开；独立文件编辑模式不启动托盘常驻服务，支持 `Ctrl+Enter` 保存、`Esc` 关闭、另存为 TXT。
- **文本编码**：读取 UTF-8、UTF-8 BOM、UTF-16 LE/BE 和系统 ANSI 文本；保存为兼容记事本的 UTF-8 with BOM。
- **其它 TXT 打开方式**：也支持把 TXT 路径作为唯一参数传给 `md3-notify.exe`，或使用 `md3-notify.exe --edit-txt <文件>`。

### scrcpy 手机投屏

- **多设备同时投屏**：按设备序列号维护独立 scrcpy 实例，启动第二台不会踢掉第一台；每台设备单独记住上次窗口位置。
- **显隐与托盘状态**：托盘左键或全局热键（默认 `Alt+.`）切换投屏显隐，不断开连接；托盘图标三态：未投屏蓝色、投屏中且可见黄色、投屏已隐藏红色。
- **启动与设备**：支持连接时自动投屏、主力机序列号、从 `adb devices -l` 刷新并选择指定设备、scrcpy.exe / adb.exe 自定义路径。
- **丰富参数设置**：设置中覆盖 scrcpy 5.x 常用与进阶参数，包括：
  - 画质与音频：视频码率、编码、固定码率 CBR、帧率、最大分辨率、渲染驱动/适配、硬件解码、自定义参数、音频来源/编码/码率/缓冲、编码器与编码参数、录制、相机模式、虚拟显示等。
  - 窗口与控制：保持活跃、保持不锁屏、关窗锁屏、置顶、无边框/全屏、窗口尺寸与标题、显示触摸点、打印 FPS、关闭音频转发、只读观看、键鼠模式、手柄、OTG、TCP/IP 连接、隧道端口等。
  - 具体 `--xxx` 参数提示直接显示在每项设置下方，且提供「附加参数」输入框追加未列出的参数。

### KDE Connect 发送到手机

- 原生调用 `kdeconnect-cli`（`CREATE_NO_WINDOW`，零黑框），设置页可懒加载并选择默认设备。
- 资源管理器右键文件 → 发送到 → 发送到手机，执行 `md3-notify.exe --send <文件>`。
- 立即弹出置底加载卡片（文件名与大小 + MD3E 环形加载动画），后台线程生成分享任务；完成后同一张卡片原地切换为绿色成功或红色失败卡片。
- 支持设置发送通知开关、成功/失败停留时长、发送完成提示音（24 种预设 + 静音）与发送进度卡片选项。
- 关闭文件传送通知时 `--send` 静默发送，不弹卡片、不播提示音。

### Syncthing 独立设置页

- 直接调用 Syncthing 本地 REST API；自动从 `config.xml` 读取 API Key 与监听地址（支持手动覆盖，不写死、不打印 API Key）。
- 实时显示服务状态（运行中 / 未启动 / 连接失败），提供启动、停止、重启、刷新、打开 Web 管理页与复制本机 Device ID。
- 同步文件夹列表显示名称、Folder ID、路径、同步类型、实时状态与共享设备；支持立即重扫、暂停/恢复、编辑、移除（二次确认，仅移出 Syncthing 配置，不删除磁盘文件）。
- 添加/编辑文件夹支持浏览目录、自动生成或修改 Folder ID、选择类型、勾选共享设备；默认套用「极速双向同步」预设（`sendreceive`、`fsWatcherEnabled=true`、`fsWatcherDelayS=1`、`ignoreDelete=false`、无文件版本控制）。
- 已配对设备列表显示在线/离线状态并支持新增/移除；待确认的新设备配对与文件夹共享请求直接在页内展示，支持一键接受或忽略。
- 托盘「外部工具 → Syncthing」提供快捷启停与打开控制台；完整版已内置 `syncthing.exe`，不依赖 SyncTrayzor。

### 定时关机与悬浮胶囊

- 托盘右键「定时关机」支持 1/5/15/30 分钟、1/2 小时、立即关机（带确认）与取消。
- 桌面右下角显示主题背景色无边框胶囊，距工作区右边缘和任务栏约 6dp；不抢焦点、不进任务栏与 Alt+Tab，鼠标点击可完全穿透。
- 倒计时用等宽字体显示，剩余不足 5 分钟图标切换为错误色；最后 60 秒弹出提醒卡片。

### 设置界面、主题与字体

- **设置窗口**：左侧分组导航 + 右侧滚动内容，分组之间用纯白圆角卡片区分；开关统一在行右侧，短数值输入框收紧，路径和命令行保留自适应宽度；未填写占位文字和说明文字使用更浅的提示色，与已填写内容区分明显。
- **主题**：13 套浅一档 MD3E 配色（云海蓝、雾薰紫、莓果粉、珊瑚桃、琥珀杏、鼠尾草绿、薄荷青、雾天蓝、靛青蓝、丁香粉紫、抹茶橄榄、暖沙褐、极简黑白），支持跟随系统/浅色/深色，切换立即全局生效并保存。
- **图标**：使用 Material Symbols Rounded（M3E）矢量路径子集，清晰且不打包整套素材包。
- **跟随系统界面字体**：兼容 noMeiryoUI，读取完整 `LOGFONTW` 经 DirectWrite GDI Interop 解析族名与字重；启动时写入 `system_font.log` 诊断日志。
- **开机自启**：默认开启，设置页与托盘状态双向同步（HKCU Run）。

### 托盘菜单与全局热键

- 托盘左键：切换投屏显隐。
- 托盘右键：
  - 打开手机投屏 / 投屏指定设备 / 连接时自动投屏
  - 通知：查看通知记录、清空通知历史、暂停剪贴板通知、暂停其它应用通知、静音提示音、测试其它通知、测试发送文件动画
  - 设置...
  - 外部工具：Syncthing、Sunshine（服务状态探测与启停）
  - 定时关机
  - 系统：开机自启、打开安装/配置目录、打开配置文件、重启程序、退出

## 技术特点

- **纯原生技术栈**：Rust + Slint 1.19.1 + windows-rs，单个 `md3-notify.exe` 约 15MB，不依赖 WebView2、Electron、Tauri、Qt 或外部脚本运行时。
- **事件驱动而非轮询**：剪贴板使用隐藏消息窗口 + `AddClipboardFormatListener`；系统通知使用 WinRT `UserNotificationListener` 后台线程；文件夹监控使用 `ReadDirectoryChangesW`；全局热键使用 `RegisterHotKey`；后台调用统一 `CREATE_NO_WINDOW` 无黑框。
- **原生浮层与动效**：通知卡片与关机胶囊使用无焦点工具窗口样式（`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`），不进任务栏与 Alt+Tab；通知栈由 Rust 按真实时间逐帧缓动并保持固定槽位，透明区域通过分层+透明样式实现跨进程点击穿透。
- **统一设计 Token**：颜色、圆角、间距、字阶、状态层、阴影与动效曲线集中在 `ui/theme/tokens.slint`；通用组件位于 `ui/components/`，图标使用 Material Symbols Rounded 矢量路径子集。
- **按需窗口与低占用**：设置、历史、剪贴板编辑器按需创建/复用，空闲时回收工作集；完整版与精简版共用同一套原生代码，仅安装包内容不同。

## 配置与数据文件

所有数据位于 `md3-notify.exe` 所在目录（默认 `%LOCALAPPDATA%\MD3Notify`）：

| 文件 | 说明 |
| --- | --- |
| `md3_config.json` | 主配置；缺失字段自动使用默认值，兼容旧字段 |
| `notify_history.json` | 通知 / 剪贴板 / 文件夹历史，默认最多 50 条 |
| `system_font.log` | 系统字体解析诊断日志（每次启动覆盖一行） |
| `pixel_warm_soft.wav` | 默认提示音基准文件，也可在设置中指定其它 `.wav` |

常用配置项包括通知字号 `NotifFontSizePx`、主题模式 `ThemeMode`、主题预设 `ThemePreset`、分来源通知规则 `SourceNotifyRules`、各来源暂停/静音字段、剪贴板点击行为 `ClipClickAction`、文件传送通知开关 `SendNotifyEnabled` 与音效 `SendSoundPreset`、投屏窗口位置 `ScrcpyWindowPositions`、Syncthing 路径/API 设置、跟随系统字体 `FollowSystemFont` 等，完整字段以 `src/config.rs` 与设置窗口为准。

## 构建

- 开发环境：Windows + Rust stable（`cargo build --release --locked` 生成 `target\release\md3-notify.exe`）。
- 无 Windows 环境交叉检查：`cargo check --offline --target x86_64-pc-windows-gnu`（要求 0 警告）。
- Slint 界面位于 `ui/`，主题 Token 与组件位于 `ui/theme/`、`ui/components/`；默认仅编入 femtovg 渲染器。
- `.github/workflows/build-rust.yml`：推送 `feat/rust-rewrite` 时构建并上传 Artifact。
- `.github/workflows/release-installer.yml`：推送与 `Cargo.toml` 版本一致的 `v*` 标签（如 `v2.6.0`）自动拉取最新 scrcpy / Syncthing，生成 Full 与 Slim 双安装包、`SHA256SUMS.txt` 与发布说明并发布公开 Release。
- 更细的历史开发记录与早期架构笔记见 [README.rust.md](README.rust.md)。

## 常见问题

- **这个软件会替换系统通知中心吗？** 不会。它通过 Windows 通知监听权限读取新通知，并用自己的卡片呈现；系统通知中心原功能不受影响。
- **为什么点「设为默认 TXT 编辑器」后还要确认？** Windows 10/11 限制程序静默修改 `.txt` 的默认打开方式（UserChoice 有系统保护）。本软件会完成注册并打开系统默认程序界面，由你在系统界面确认一次。
- **通知卡片会不会挡住下面的软件操作？** 透明空白区域不会；鼠标不在卡片上时整个透明区域点击穿透到下层窗口，只有鼠标进入卡片才响应悬停和点击。
- **为什么通知卡片不在任务栏 / Alt+Tab 里？** 通知与关机胶囊是 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` 无焦点浮层，按设计不占任务栏也不抢焦点。
- **完整版和精简版怎么选？** 想开箱即用、自动带最新 scrcpy 与 Syncthing 选完整版；已有工具或只需要通知、剪贴板、TXT 编辑器、定时关机等，选精简版。
- **投屏启动失败？** 检查设置中的 `scrcpy.exe` / `adb.exe` 路径、是否连接了设备，以及多设备时是否选择了指定设备或填写主力机序列号。
- **Syncthing 无法连接？** 确认完整版已安装或指定了 `syncthing.exe` 路径，并在设置中刷新服务状态；API Key 留空时会自动读取 `config.xml`。
- **安装包提示文件被占用？** 安装器会尝试结束相关进程；若仍失败，请手动退出托盘程序及相关 scrcpy / Syncthing 后再试。

## License

MIT。完整版安装包内置的 scrcpy 与 Syncthing 分别遵循其各自开源许可（见安装目录对应 `LICENSE.txt`）。
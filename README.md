# MD3 Notify for Windows

[English](README.en.md) | 简体中文

一套轻量、开箱即用的 Windows **Material Design 3** 桌面通知与跨端效率工具，基于 **PowerShell 5.1 + WPF**，集成平滑多卡片堆叠弹窗、虚拟化通知与剪贴板历史、多应用通知接管（KDE Connect / Telegram / SyncTrayzor）、剪贴板编辑器、右键发文件到手机，以及随包内置的 **`scrcpy` 手机投屏与图形化设置面板**。

## 界面预览

| 剪贴板通知卡片 | 剪贴板编辑窗口 | MD3 通知记录 |
| :---: | :---: | :---: |
| <img src="screenshots/notification-card.png" alt="剪贴板通知卡片" width="300"> | <img src="screenshots/clipboard-editor.png" alt="剪贴板编辑窗口" width="230"> | <img src="screenshots/notification-history.png" alt="MD3 通知记录窗口" width="230"> |

## 功能亮点

### 1. Material Design 3 通知卡片
- **浅色 / 深色主题自适应**：自动跟随 Windows 系统主题（`AppsUseLightTheme`），统一表面层级色板与 `Roboto` / `Material Symbols Rounded` 图标（离线/无字体时自动回退矢量路径）。
- **清晰高分屏渲染**：`Per-Monitor V2 DPI` 感知，统一使用 `TextFormattingMode="Ideal"` + `ClearType` + `UseLayoutRounding="True"`，并继承 Windows 系统消息字体（完整兼容 **noMeiryoUI** 自定义字体与 Emoji）。
- **平滑多卡片堆叠**：支持 `BottomRight` / `TopRight` / `TopCenter` 三种位置，最多同时显示 5 条，新卡片将旧卡片柔和推开，悬停暂停倒计时、点击触发对应动作。
- **温和提示音**：内置 `pixel_warm_soft.wav`，可按类型独立开关或替换为任意 `.wav` 文件，托盘支持一键静音。

### 2. 高性能通知与剪贴板历史（左键托盘图标打开）
- **原生虚拟化列表**：采用编译级 C# 视图模型 + WPF `ListBox`（`VirtualizingStackPanel` 回收模式）+ 编译 XAML `DataTemplate`，切换分组流畅、低内存占用。
- **窗口常驻与空闲预热**：关闭窗口采用 `Hide()` 复用（仅重启/退出时销毁），启动 1.5 秒空闲后自动静默预热，打开几乎无延迟。
- **动态换行分组筛选**：顶部采用 `WrapPanel` 自动换行胶囊芯片，实时显示等宽计数（`tnum`）。除 `全部`、`手机通知`、`剪贴板` 外，自动为 `WatchedApps` 中的应用生成专属分组（默认已内置 `Telegram` 与 `SyncTrayzor`）。
- **MD3E 三槽紧凑卡片**：左侧类型图标、中间自适应正文（剪贴板自动隐藏重复来源标签）、右侧对齐精简时间（当天 `HH:mm`，往日 `MM-dd HH:mm`）与一键复制按钮；**点击整张卡片直接编辑**。
- **持久化存储**：历史记录保存在 `notify_history.json`（默认保留最近 200 条，含可选 `Source` 来源字段，兼容旧版记录）。

### 3. 剪贴板快捷编辑器
- 三段式极简布局：顶部来源标识与「保存为 TXT / 完成」按钮、圆角编辑区、底部字数统计与快捷键提示。
- `Ctrl+Enter` / `完成` 写回剪贴板，`Esc` 取消，自动记住窗口尺寸（`editor_state.json`）。

### 4. 多应用通知接管与智能点击跳转
- **KDE Connect 手机通知**：自动接管 Windows 通知中心里的手机通知，点击弹窗直接唤起/置顶主力机 `scrcpy` 投屏。
- **Telegram / AyuGram**：自动收录至 `Telegram` 分组，点击弹窗自动恢复或启动对应客户端（支持 `TelegramExePath` 与 `tg://` 兜底）。
- **SyncTrayzor**：自动收录至 `SyncTrayzor` 分组，点击弹窗默认直接打开目标同步文件夹（默认 `E:\截图`，可通过 `SyncTrayzorFolder` 自定义，留空则回退为打开软件）。
- **自由扩展**：在 `md3_config.json` 的 `WatchedApps` 数组中追加任意 Windows 通知显示名，即可自动监听、建组并尝试唤醒对应进程。

### 5. 内置 `scrcpy` 手机投屏与管理
- **随包自动内置**：GitHub Actions 构建安装包时自动拉取最新 `Genymobile/scrcpy` Windows 绿色版并打包至 `scrcpy\`，开箱即用；`Resolve-ScrcpyExe` 优先使用内置目录，找不到再回退系统 `PATH` / `WinGet`。
- **主力机与多机管理**：可在设置中指定 **主力机**（`ScrcpySerial`）。设置后，托盘「打开手机投屏」、点击手机通知和「连接时自动投屏」默认只打开/置顶主力机；其他设备（如测试机）可通过托盘 **「投屏指定设备 ▸」** 子菜单一键单独打开。
- **连接时自动投屏**：启动 2.5 秒后自动扫描 `adb` 设备并打开目标窗口，之后每 5 秒检测新连接。手动关闭窗口不会反复重开，断开重连后自动恢复；托盘支持一键勾选开关。
- **3 标签页图形化「投屏设置 (scrcpy)」**：右键托盘即可可视化配置并持久化到 `md3_config.json`，支持 **「保存并重开投屏」**：
  - **常用与窗口**：主力机、自动投屏、`--turn-screen-off`、`--stay-awake`、`--power-off-on-close`、`--always-on-top`、`--window-borderless`（Windows 默认关闭以免无标题栏难拖动）、`--fullscreen`、`--disable-screensaver`、`--show-touches`、窗口高度（默认 `1080`）、窗口标题。
  - **画质与音频**：默认开启 `--no-audio`（不转发手机音频），支持 `--audio-dup`、音频来源、`--max-size`、`--max-fps`、`--video-bit-rate`、视频编码（H.264 / H.265 / AV1）、画面旋转。
  - **控制与高级**：默认开启 `--no-clipboard-autosync`（将剪贴板同步交由 KDE Connect，避免重复弹窗），支持 `--no-control`、`--no-mouse-hover`、`--no-power-on`、键鼠模式（`sdk` / `uhid` / `aoa` / `disabled`）、快捷键修饰键及自由附加参数。

### 6. KDE Connect 右键发送文件与稳定运行
- **右键「发送到 → 发送到手机」**：带 MD3 状态卡片与流动进度条，支持离线检测与多设备选择。
- **零黑框后台启动**：通过 `wscript.exe` + `run_hidden.vbs` 静默运行。
- **异常保护与日志**：全局捕获 WPF 与 AppDomain 未处理异常写入 `crash.log`，`scrcpy` 启动/退出信息写入 `scrcpy_error.log`，防止单次异常带崩整个托盘程序。

## 环境要求

- Windows 10 / 11（内置 **PowerShell 5.1 + WPF**，无需额外运行库）
- *可选*：
  - **KDE Connect**：用于手机通知同步、跨端剪贴板和右键发送文件
  - **USB 调试 / 无线调试**：首次使用 `scrcpy` 投屏需在手机端授权调试

## 安装方式

### 方式一：安装包（推荐）
前往 [Releases](https://github.com/fantasy467/md3-notify-windows/releases) 下载最新的 `MD3Notify-Setup-vX.Y.exe`，双击安装即可：
- 默认安装到 `%LOCALAPPDATA%\MD3Notify`（**无需管理员权限**，简体中文向导）。
- 自动随包内置 `MaterialSymbolsRounded.ttf` 与最新版 `scrcpy`。
- **覆盖升级**时自动先停止旧进程，完整保留 `md3_config.json`、`notify_history.json` 和 `editor_state.json`。
- 自动添加开机自启与右键「发送到手机」，可在 Windows **设置 → 应用** 中卸载。

### 方式二：免安装脚本版
1. 将项目解压到固定目录（例如 `D:\MD3Notify`）。
2. 双击运行 **`一键安装.bat`**（后续如需手动重启，双击 `run_hidden.vbs` 或在托盘右键选择「重启脚本」）。

## 托盘菜单与操作

- **左键单击托盘图标**：打开通知与剪贴板历史记录
- **右键托盘图标**：
  - **打开手机投屏**（加粗置顶，直接打开/置顶主力机或全部已连接设备）
  - **投屏指定设备 ▸**（实时列出当前所有在线设备，单独手动打开测试机）
  - **投屏设置 (scrcpy)**（打开 3 标签页图形化设置窗口）
  - **连接时自动投屏**（勾选开关）
  - 暂停剪贴板通知 / 暂停手机通知 / 静音提示音 / 测试手机通知卡片
  - 重启脚本 / 退出

## 配置说明（`md3_config.json`）

| 参数 | 说明 | 默认值 |
| --- | --- | --- |
| `CardPosition` | 弹窗位置：`BottomRight` / `TopRight` / `TopCenter` | `"BottomRight"` |
| `TopOffsetPx` | 顶部模式距屏幕上边缘像素 | `42` |
| `EdgeOffsetPx` | 贴边微调偏移像素 | `6` |
| `ClipDisplayMs` | 剪贴板卡片停留时长（毫秒） | `1500` |
| `NotifDisplayMs` | 手机通知卡片停留时长（毫秒） | `3000` |
| `SendSuccessMs` | 发送文件成功卡片停留时长（毫秒） | `2600` |
| `CornerRadius` | 卡片圆角半径 | `20` |
| `NotifSoundEnabled` | 手机通知提示音开关 | `true` |
| `ClipSoundEnabled` | 剪贴板提示音开关 | `false` |
| `NotifSoundFile` | 相对文件名或 `.wav` 完整路径（留空用系统默认） | `"pixel_warm_soft.wav"` |
| `DeviceId` | KDE Connect 默认设备 ID（可选） | `""` |
| `DeviceLabel` | 发送弹窗显示的设备名 | `"My Phone"` |
| `WatchedApps` | 监听并自动建立历史分组的通知来源应用 | `["KDE Connect", "AyuGram", "Telegram", "SyncTrayzor"]` |
| `TelegramExePath` | 自定义 Telegram / AyuGram 可执行文件路径（可选） | `""` |
| `SyncTrayzorFolder` | 点击 SyncTrayzor 通知打开的目录（留空则打开软件） | `"E:\\截图"` |
| `PhoneScrcpyEnabled` | 是否启用 `scrcpy` 投屏集成 | `true` |
| `AutoOpenScrcpy` | 检测到调试连接时自动打开投屏 | `true` |
| `ScrcpyExePath` | 自定义 `scrcpy.exe` 路径（默认优先内置 `scrcpy\`） | `""` |
| `ScrcpySerial` | 主力机设备序列号或 IP:端口 | `""` |
| `ScrcpyArgs` | `scrcpy` 启动参数 | `"--turn-screen-off --stay-awake --no-audio --no-clipboard-autosync --window-height=1080"` |

## 卸载

- **安装包版**：在 Windows **设置 → 应用** 中卸载 **MD3 Notify for Windows**。
- **脚本版**：运行 `powershell -ExecutionPolicy Bypass -File .\uninstall.ps1` 后从托盘退出。

## 常见问题

- **KDE Connect 收不到 Google / Gemini 通知？**
  在手机 **KDE Connect → 通知同步设置** 中搜索 `Google`，手动「取消勾选 → 再重新勾选」一次以写入本地白名单。
- **打开无边框投屏（`--window-borderless`）后如何移动或关闭？**
  Windows 下无边框窗口没有标题栏，关闭请聚焦窗口后按 **`Alt + F4`**（或在任务栏预览中点 `×`）。建议在「投屏设置」中保持关闭无边框。
- **遇到意外退出或投屏启动失败？**
  查看安装目录下的 `crash.log` 或 `scrcpy_error.log`。

## License

MIT

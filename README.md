# MD3 Notify for Windows

简体中文 | [English](README.en.md)

一套轻量、开箱即用的 Windows **Material Design 3** 桌面通知与跨端效率工具，基于 **PowerShell 5.1 + WPF**，集成平滑多卡片堆叠弹窗、虚拟化通知与剪贴板历史、多应用通知接管（KDE Connect / Telegram / SyncTrayzor）、类 Android 剪贴板编辑器、右键发送文件到手机，以及随包内置的 **`scrcpy` 手机投屏与5标签页图形化设置**。

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)](#环境要求与安装)
[![PowerShell](https://img.shields.io/badge/PowerShell-5.1-5391FE?logo=powershell&logoColor=white)](#环境要求与安装)
[![Material Design 3](https://img.shields.io/badge/Material-Design%203-6750A4)](#核心功能)
[![License](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/fantasy467/md3-notify-windows?label=release)](https://github.com/fantasy467/md3-notify-windows/releases)
[![KDE Connect Shizuku](https://img.shields.io/badge/KDE%20Connect-Shizuku%20Edition-3DAEE9?logo=kde&logoColor=white)](https://github.com/fantasy467/kdeconnect-android-shizuku)
[![KDE Connect Desktop](https://img.shields.io/badge/KDE%20Connect-Official%20Windows-1D99F3?logo=kde&logoColor=white)](https://github.com/KDE/kdeconnect-kde)

> **推荐使用 [Shizuku 版 KDE Connect（Android）](https://github.com/fantasy467/kdeconnect-android-shizuku)**：支持 Android 10+ 通过 Shizuku 在后台自动同步剪贴板，保留 KDE Connect 的全部常规功能，与本项目的通知转发和跨端剪贴板体验更搭；电脑端仍使用[官方 Windows 版 KDE Connect](https://github.com/KDE/kdeconnect-kde)。

## 界面预览

| 手机通知卡片 | 剪贴板编辑窗口 | MD3 通知记录 | 托盘右键菜单 |
| :---: | :---: | :---: | :---: |
| <img src="screenshots/notification-card.png" alt="手机通知卡片" width="250"> | <img src="screenshots/clipboard-editor.png" alt="剪贴板编辑窗口" width="200"> | <img src="screenshots/notification-history.png" alt="MD3 通知记录窗口" width="170"> | <img src="screenshots/tray-menu.png" alt="托盘右键菜单" width="120"> |

### 设置窗口（5标签页）

| 投屏 | 画质与控制 | 通知卡片 | 应用与跳转 |
| :---: | :---: | :---: | :---: |
| <img src="screenshots/settings-mirroring.png" alt="设置 · 投屏" width="190"> | <img src="screenshots/settings-video-control.png" alt="设置 · 画质与控制" width="190"> | <img src="screenshots/settings-notification-cards.png" alt="设置 · 通知卡片" width="190"> | <img src="screenshots/settings-apps-actions.png" alt="设置 · 应用与跳转" width="190"> |

## 核心功能

### 1. MD3 通知卡片与多卡片平滑堆叠

- **高分屏清晰渲染**：完整支持 Windows `Per-Monitor V2 DPI`，所有 WPF 窗口统一使用 `TextFormattingMode="Ideal"`、`TextRenderingMode="ClearType"` 与 `UseLayoutRounding="True"`，并继承 `[System.Windows.SystemFonts]::MessageFontFamily`（兼容 **noMeiryoUI** 自定义系统字体与 Emoji 回退）。
- **浅色 / 深色主题自适应**：自动读取 Windows `AppsUseLightTheme`，统一 Material Design 3 Surface Container 色板、圆角与描边；图标字体与正文严格隔离。
- **三位置弹窗**：支持 `BottomRight`（右下角）、`TopRight`（右上角）、`TopCenter`（上方居中），可通过设置窗口或 `md3_config.json` 调整。
- **平滑多卡片堆叠**：新通知淡入滑入，旧卡片平滑上推（`CubicEase EaseOut`），最多同时显示5条（`MaxStackedToasts`），每张卡片独立倒计时。
- **悬停暂停、点击关闭或跳转**：鼠标悬停在卡片上时暂停自动消失；普通通知点击关闭，已接管的手机通知或应用通知点击触发对应跳转动作。
- **柔和提示音**：内置 `pixel_warm_soft.wav`，支持手机通知与剪贴板提示音独立开关、自定义 `.wav` 文件与托盘一键静音。

### 2. 类 Android 剪贴板编辑器

- 点击剪贴板弹窗卡片即可打开极简编辑窗口，采用「顶栏（来源 + 保存为 TXT / 完成靠右）+ 圆角编辑区 + 底部状态栏（`tnum` 字数统计与快捷键提示）」三段式布局。
- `Ctrl+Enter` 或点击「完成」将编辑内容写回剪贴板并关闭窗口；按 `Esc` 取消。
- 支持 **保存为 TXT**，自动记住上一次窗口宽高并保存到 `editor_state.json`。

### 3. 虚拟化通知与剪贴板历史窗口

- **原生虚拟化列表**：使用编译级 C# 视图模型（`Md3HistoryCardVm`）+ WPF `ListBox`（`VirtualizingStackPanel` 回收模式）+ 编译 XAML `DataTemplate`，切换分组流畅、可视树内存占用低。
- **图标与画刷缓存**：`md3_theme.ps1` 缓存图标字体路径与已 `Freeze()` 的画刷，减少重复磁盘 I/O。
- **窗口常驻与空闲预热**：关闭历史窗口时仅 `Hide()` 复用（重启/退出时销毁），启动约1.5秒空闲后自动静默预热，二次打开几乎无延迟。
- **自动换行分组筛选**：顶部使用 `WrapPanel` 自动换行胶囊筛选标签，实时显示各分组数量。固定分组为 **全部 / 手机通知 / 剪贴板**，并自动为 `WatchedApps` 中的应用生成专属分组（默认含 **Telegram**、**SyncTrayzor**）。
- **卡片操作**：采用三槽布局（图标 / 全宽正文 / 时间 + 复制按钮）；时间使用等宽数字（当天 `HH:mm`，非当天 `MM-dd HH:mm`）；一键复制成功后图标切换为勾号反馈；点击整张卡片进入编辑（剪贴板记录）；支持一键清空记录。
- **本地持久化**：历史记录保存在 `notify_history.json`，默认保留最近200条，含可选 `Source` 来源字段并兼容旧版记录。

### 4. 多应用通知接管与一键跳转

- **KDE Connect 手机通知**：自动接管 Windows 通知中心里的手机通知并显示为 MD3 卡片；点击卡片直接打开/置顶对应手机的 `scrcpy` 投屏窗口。手机端推荐 [Shizuku 版 KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku)，电脑端使用[官方 Windows 版 KDE Connect](https://github.com/KDE/kdeconnect-kde)。
- **Telegram / AyuGram**：监听并收录通知至 `Telegram` 分组；点击弹窗自动恢复或启动对应客户端，支持自定义 `TelegramExePath`，未找到程序时尝试 `tg://` 协议兜底。
- **SyncTrayzor**：监听并收录同步通知至 `SyncTrayzor` 分组；点击弹窗默认打开目标文件夹（默认 `E:\截图`，可通过 `SyncTrayzorFolder` 自定义，留空则回退为打开 SyncTrayzor 软件）。
- **自由扩展 `WatchedApps`**：在 `md3_config.json` 的 `WatchedApps` 数组中追加任意 Windows 通知显示名，即可自动监听、建立历史分组并尝试唤醒对应进程。

### 5. 内置 `scrcpy` 手机投屏与多设备管理

- **随包内置便携版**：GitHub Actions 发布流自动拉取最新 `Genymobile/scrcpy` Windows 64位便携版并打入安装包的 `scrcpy\` 目录；`Resolve-ScrcpyExe` 优先检测脚本同目录 `.\scrcpy\scrcpy.exe`，再依次回退自定义 `ScrcpyExePath`、系统 `PATH` 与 `WinGet`。
- **主力机与多机管理**：可在「设置 → 投屏」指定主力机 `ScrcpySerial`；设置后「打开手机投屏」、点击手机通知与「连接时自动投屏」默认只打开/置顶主力机。其他在线设备可通过托盘 **「投屏指定设备 ▸」** 子菜单单独打开。
- **连接时自动投屏**：启动约2.5秒后自动扫描 `adb` 设备并打开目标投屏，之后每5秒检测新连接；手动关闭窗口不会反复重开，断开重连后自动恢复；托盘菜单可直接勾选开关。
- **秒显秒隐不断连**：左键点击托盘图标或按全局快捷键可立即显示/隐藏主力机投屏窗口。隐藏仅调用 `ShowWindow(SW_HIDE)` 收起窗口，不断开 `scrcpy` 连接、不占任务栏，再次显示无需重连；退出/重启脚本时会自动恢复被隐藏的投屏窗口。
- **双色状态图标**：正常状态使用蓝色托盘图标 `app_icon.ico`；隐藏投屏时切换为整体绿色的 `app_icon_hidden.ico`，悬停提示同步显示当前恢复快捷键。
- **可自定义全局快捷键**：默认 `Alt+.`，可在「设置 → 投屏」修改（如 `Ctrl+Shift+M`，留空禁用）并实时注册生效；支持 Alt / Ctrl / Shift / Win 组合、字母/数字、F1–F12 与常见符号键。
- **默认启动参数**：`--turn-screen-off --stay-awake --no-audio --no-clipboard-autosync --window-height=1080`，其余参数均可在图形化设置中调整。

### 6. 5标签页图形化设置窗口

- 托盘右键 **设置…** 打开统一的 Material Design 3 设置窗口，包含 **投屏 / 画质与控制 / 通知卡片 / 应用与跳转 / KDE Connect** 5个标签页，覆盖全部配置项。
- 底部支持「取消」「保存」「保存并重开投屏」；保存后写入 `md3_config.json`，大部分设置立即生效，快捷键修改会立即重新注册。

### 7. KDE Connect 右键发送文件

- 资源管理器右键任意文件选择 **发送到 → 发送到手机**，即可通过 KDE Connect 发送到已配对手机。
- 发送过程显示 MD3 状态卡片与流动进度条，支持离线检测、失败报错常驻以及多台手机在线时的 MD3 选择卡片。
- 自动识别在线设备 ID 并记忆；也可在设置中固定 `DeviceId` 与显示名称 `DeviceLabel`。

### 8. 提示音、零黑框启动与日志

- **零黑框后台启动**：通过 `wscript.exe` + `run_hidden.vbs` 静默运行，避免 Windows 11 Terminal 闪窗。
- **全局异常保护**：捕获 WPF `DispatcherUnhandledException` 与 `AppDomain.UnhandledException`，完整堆栈写入 `crash.log`，防止单次界面异常带崩整个托盘程序。
- **投屏日志**：`scrcpy` 启动参数、退出码与快捷键注册异常写入 `scrcpy_error.log`；多机报错与未授权提示直接弹窗展示。

## 日常操作方式

### 托盘图标与全局快捷键

| 操作 | 效果 |
| --- | --- |
| **左键单击托盘图标** | 显示/隐藏主力机 `scrcpy` 投屏窗口（未运行时则启动投屏）；隐藏时托盘图标整体由蓝变绿 |
| **全局快捷键 `Alt+.`** | 与左键一致，秒显/秒隐主力机投屏；可在「设置 → 投屏」自定义并实时生效 |
| **鼠标悬停托盘图标** | 显示提示文本；隐藏投屏时提示当前恢复快捷键（如 `MD3 通知卡片（投屏已隐藏，Alt+. 恢复）`） |
| **右键单击托盘图标** | 打开分组后的托盘菜单（投屏 / 通知 / 系统） |

### 右键菜单三大分组

| 分组 | 菜单项 | 说明 |
| --- | --- | --- |
| **投屏** | 打开手机投屏 | 加粗置顶；有主力机时只打开/置顶主力机，否则打开全部已连接手机 |
| | 投屏指定设备 ▸ | 实时列出在线设备（主力机带 `[主力机]` 标记），可单独打开测试机 |
| | 连接时自动投屏 | 勾选开关，实时保存到 `md3_config.json` |
| **通知** | 查看通知记录 | 打开虚拟化通知与剪贴板历史窗口 |
| | 通知开关 ▸ | 包含「暂停剪贴板通知」「暂停手机通知」「静音提示音」三个可勾选项 |
| | 测试手机通知卡片 | 立即弹出一条手机通知样式测试卡片 |
| **系统** | 设置… | 打开5标签页 MD3 设置窗口 |
| | 重启脚本 | 安全恢复隐藏窗口并静默重启主脚本 |
| | 退出 | 恢复隐藏投屏窗口、清理托盘图标并完全退出 |

### 通知卡片、剪贴板编辑器与历史窗口操作

| 对象 | 操作 | 效果 |
| --- | --- | --- |
| **通知卡片** | 鼠标悬停 | 暂停自动消失倒计时；移开后继续 |
| | 点击普通通知 | 关闭卡片 |
| | 点击 KDE Connect 手机通知 | 打开/置顶对应手机 `scrcpy` 投屏 |
| | 点击 Telegram / AyuGram 通知 | 恢复或启动对应客户端 |
| | 点击 SyncTrayzor 通知 | 打开 `SyncTrayzorFolder` 目标文件夹（留空则打开软件） |
| | 点击剪贴板卡片 | 弹出类 Android 剪贴板编辑窗口 |
| **剪贴板编辑器** | `Ctrl+Enter` 或点击「完成」 | 将编辑内容写回剪贴板 |
| | `Esc` | 取消编辑并关闭窗口 |
| | 点击「保存为 TXT」 | 将当前编辑内容另存为 `.txt` 文件 |
| | 调整窗口大小后关闭 | 自动记忆尺寸到 `editor_state.json`，下次恢复 |
| **历史窗口** | 点击顶部筛选标签 | 切换 全部 / 手机通知 / 剪贴板 / Telegram / SyncTrayzor / 自定义应用分组 |
| | 点击卡片右侧复制按钮 | 复制该条完整内容，图标切换为勾号反馈 |
| | 点击剪贴板记录整张卡片 | 打开编辑器修改并写回剪贴板 |
| | 点击「清空记录」 | 清空全部通知与剪贴板历史 |
| | 关闭窗口 | 隐藏复用而非销毁，再次打开响应更快 |

### 5个设置标签页

| 标签页 | 配置项 |
| --- | --- |
| **投屏** | 主力机 `ScrcpySerial`（不指定 / 在线设备 / 离线保存值）、启用 `scrcpy` 投屏集成 `PhoneScrcpyEnabled`、连接时自动投屏 `AutoOpenScrcpy`、`--turn-screen-off`、`--stay-awake`、`--power-off-on-close`、`--always-on-top`、`--window-borderless`（Windows 建议关闭）、`--fullscreen`、`--disable-screensaver`、`--show-touches`、窗口高度（默认1080）、自定义窗口标题、自定义 `scrcpy.exe` 路径、显隐投屏全局快捷键（默认 `Alt+.`，留空禁用） |
| **画质与控制** | `--no-audio`、`--audio-dup`、`--no-clipboard-autosync`、`--no-control`、`--no-mouse-hover`、`--no-power-on`、最高分辨率 `--max-size`、最高帧率 `--max-fps`、视频码率（如 `8M` / `12M`）、视频编码（默认 / H.264 / H.265 / AV1）、音频来源（默认设备输出 / 麦克风）、画面旋转（自动 / 0° / 90° / 180° / 270°）、键盘与鼠标模式（`sdk` / `uhid` / `aoa` / `disabled`）、快捷键修饰键（默认 `lalt,lsuper` / 左 Alt / 左 Ctrl / 左 Win）、自由附加参数 |
| **通知卡片** | 弹窗位置、圆角、顶部偏移、边缘偏移、剪贴板停留时长、手机通知停留时长、最大堆叠数、卡片间距、手机通知提示音开关、剪贴板更新提示音开关、提示音文件路径 |
| **应用与跳转** | 监听并自动分组的应用 `WatchedApps`（每行一个 Windows 通知显示名）、SyncTrayzor 点击打开目录 `SyncTrayzorFolder`（留空打开软件）、Telegram / AyuGram 路径 `TelegramExePath`（留空自动查找） |
| **KDE Connect** | 默认设备 ID `DeviceId`（右键发送到手机）、显示设备名 `DeviceLabel`、发送成功卡片停留时长 `SendSuccessMs` |

## 环境要求与安装

### 环境要求

- **Windows 10 / 11**（使用系统自带 **PowerShell 5.1 + WPF**，无需额外运行库）。
- *可选*：
  - **KDE Connect**：手机端推荐 [Shizuku 版 KDE Connect（Android）](https://github.com/fantasy467/kdeconnect-android-shizuku)，电脑端使用[官方 Windows 版 KDE Connect](https://github.com/KDE/kdeconnect-kde)，完成配对后可用于手机通知同步、跨端剪贴板与右键发送文件。
  - **手机 USB 调试 / 无线调试**：首次使用 `scrcpy` 投屏需在手机端授权调试。

### 方式一：安装包（推荐）

前往 [Releases](https://github.com/fantasy467/md3-notify-windows/releases) 下载最新的 `MD3Notify-Setup-vX.Y.exe` 双击安装：

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，**无需管理员权限**，简体中文安装向导。
- 自动随包内置 `MaterialSymbolsRounded.ttf`（及字体资源）与最新版便携 `scrcpy`。
- **覆盖升级**时自动停止旧进程，并完整保留 `md3_config.json`、`notify_history.json` 与 `editor_state.json`。
- 自动添加开机自启与资源管理器右键「发送到手机」，可在 Windows **设置 → 应用** 中卸载。

> **覆盖升级遇到错误代码 5（`adb.exe` / `AdbWinApi.dll` / `AdbWinUsbApi.dll` 被占用）**：先退出托盘图标，再运行以下命令结束残留进程，然后回到安装窗口点击「重试」：
>
> ```powershell
> taskkill /F /IM scrcpy.exe /IM adb.exe
> ```

### 方式二：免安装压缩包

1. 从 Releases 下载免安装 zip，解压到固定目录（例如 `D:\MD3Notify`）。
2. 双击运行 **`一键安装.bat`**，自动生成配置、创建开机自启与右键「发送到手机」，并静默启动。
3. 后续手动重启可双击 `run_hidden.vbs`，或在托盘右键选择「重启脚本」。

### 启动报错排查命令

如果遇到启动异常，可在 PowerShell 中运行以下命令查看完整输出（将路径替换为实际安装目录）：

```powershell
powershell -STA -NoProfile -ExecutionPolicy Bypass -File "D:\MD3Notify\clip_notify.ps1"
```

同时查看程序目录下的 `crash.log` 与 `scrcpy_error.log`。

## `md3_config.json` 主要配置字段速查表

| 参数 | 说明 | 默认值 |
| --- | --- | --- |
| `CardPosition` | 弹窗位置：`BottomRight` / `TopRight` / `TopCenter` | `"BottomRight"` |
| `TopOffsetPx` | 顶部模式距屏幕上边缘像素 | `42` |
| `EdgeOffsetPx` | 贴边微调偏移像素 | `6` |
| `CornerRadius` | 卡片圆角半径 | `20` |
| `ClipDisplayMs` | 剪贴板卡片停留时长（毫秒） | `1500` |
| `NotifDisplayMs` | 手机通知卡片停留时长（毫秒） | `3000` |
| `SendSuccessMs` | 发送文件成功卡片停留时长（毫秒） | `2600` |
| `MaxStackedToasts` | 同时显示的最大通知卡片数 | `5` |
| `ToastGapPx` | 卡片堆叠间距（像素） | `10` |
| `NotifSoundEnabled` | 手机通知提示音开关 | `true` |
| `ClipSoundEnabled` | 剪贴板提示音开关 | `false` |
| `NotifSoundFile` | 相对文件名或 `.wav` 完整路径（留空用系统默认） | `"pixel_warm_soft.wav"` |
| `WatchedApps` | 监听并自动建立历史分组的通知来源应用 | `["KDE Connect", "AyuGram", "Telegram", "SyncTrayzor"]` |
| `TelegramExePath` | 自定义 Telegram / AyuGram 可执行文件路径（可选） | `""` |
| `SyncTrayzorFolder` | 点击 SyncTrayzor 通知打开的目录（留空则打开软件） | `"E:\\截图"` |
| `PhoneScrcpyEnabled` | 是否启用 `scrcpy` 投屏集成 | `true` |
| `AutoOpenScrcpy` | 检测到调试连接时自动打开投屏 | `true` |
| `ScrcpyExePath` | 自定义 `scrcpy.exe` 路径（默认优先内置 `scrcpy\`） | `""` |
| `ScrcpySerial` | 主力机设备序列号或 `IP:端口` | `""` |
| `ScrcpyArgs` | `scrcpy` 启动参数 | `"--turn-screen-off --stay-awake --no-audio --no-clipboard-autosync --window-height=1080"` |
| `ToggleHotkey` | 全局显示/隐藏投屏快捷键（留空禁用） | `"Alt+."` |
| `DeviceId` | KDE Connect 默认设备 ID（可选） | `""` |
| `DeviceLabel` | 右键发送弹窗显示的设备名 | `"My Phone"` |

> 建议优先通过「设置…」窗口修改；设置会立即写回 `md3_config.json`。运行过程中还会生成 `notify_history.json`（历史记录）、`editor_state.json`（窗口大小）、`crash.log` 与 `scrcpy_error.log`。

## 项目文件说明

| 文件 / 目录 | 说明 |
| --- | --- |
| `clip_notify.ps1` | 主程序：通知卡片、剪贴板监听与编辑器、虚拟化历史窗口、托盘菜单、全局快捷键、5标签页设置、通知接管与 `scrcpy` 管理 |
| `md3_theme.ps1` | 统一 MD3 主题模块：浅/深色 Surface Container 色板、系统字体继承、图标字体与画刷缓存、Shape Token |
| `send_to_phone.ps1` | KDE Connect 右键发送文件：设备发现、进度卡片、离线检测与多设备选择 |
| `install.ps1` | 安装脚本：配置生成、开机自启、右键「发送到手机」与静默启动 |
| `uninstall.ps1` | 卸载清理脚本 |
| `一键安装.bat` | 免安装脚本版一键安装入口 |
| `run_hidden.vbs` | 零黑框后台启动包装（安装时生成/使用） |
| `installer.iss` | Inno Setup 安装包脚本（简体中文向导） |
| `.github/workflows/release-installer.yml` | GitHub Actions 发布流：推送 `v*` 标签自动拉取字体与最新版 `scrcpy`，构建并上传安装包 |
| `app_icon.ico` | 常规状态蓝色应用/托盘图标 |
| `app_icon_hidden.ico` | 隐藏投屏状态绿色托盘图标 |
| `pixel_warm_soft.wav` | 内置柔和提示音 |
| `fonts/` | 内置 `Roboto` 与 `Material Symbols Rounded` 字体资源 |
| `md3_config.example.json` | `md3_config.json` 配置示例 |
| `README.md` / `README.en.md` | 中文 / 英文说明文档 |
| `screenshots/` | 界面预览截图 |
| `LICENSE` | MIT 开源许可证 |

## 卸载

- **安装包版**：在 Windows **设置 → 应用** 中卸载 **MD3 Notify for Windows**。
- **脚本版**：运行 `powershell -ExecutionPolicy Bypass -File .\uninstall.ps1` 后从托盘退出。

## 常见问题

- **覆盖升级报错代码 5？**
  先退出托盘图标，再运行 `taskkill /F /IM scrcpy.exe /IM adb.exe`，随后点击安装窗口的「重试」。
- **[KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) 收不到 Google / Gemini 通知？**
  在手机 **KDE Connect → 通知同步设置** 中搜索 `Google`，手动「取消勾选 → 再重新勾选」一次以写入本地白名单。
- **打开无边框投屏（`--window-borderless`）后如何移动或关闭？**
  Windows 下无边框窗口没有标题栏，关闭请聚焦窗口后按 **`Alt + F4`**（或在任务栏预览中点 `×`）。建议在「设置 → 投屏」中保持关闭无边框。
- **遇到意外退出或投屏启动失败？**
  查看安装目录下的 `crash.log` 或 `scrcpy_error.log`，或使用上文「启动报错排查命令」运行查看输出。

## License

MIT
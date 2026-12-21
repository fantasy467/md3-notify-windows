# MD3 Notify for Windows

简体中文 | [English](README.en.md)

一套轻量、零依赖的 Windows PowerShell 通知工具，采用 **Material Design 3** 白色圆角卡片风格，内置平滑多卡片堆叠动画、剪贴板快捷编辑、本地通知记录和温和提示音。

> **推荐使用 [Shizuku 版 KDE Connect（Android）](https://github.com/fantasy467/kdeconnect-android-shizuku)**：支持 Android 10+ 通过 Shizuku 在后台自动同步剪贴板，保留 KDE Connect 的全部常规功能，与本项目的通知转发和跨端剪贴板体验更搭；电脑端仍使用[官方 Windows 版 KDE Connect](https://github.com/KDE/kdeconnect-kde)。

## 界面预览

| 剪贴板通知卡片 | 剪贴板编辑窗口 | MD3 通知记录 |
| :---: | :---: | :---: |
| <img src="screenshots/notification-card.png" alt="剪贴板通知卡片" width="300"> | <img src="screenshots/clipboard-editor.png" alt="剪贴板编辑窗口" width="230"> | <img src="screenshots/notification-history.png" alt="MD3 通知记录窗口" width="230"> |

## 功能亮点

- **MD3 通知卡片**：高分屏清晰渲染（WPF + `SetProcessDPIAware`），支持 `BottomRight` / `TopRight` / `TopCenter` 三种位置，悬停暂停消失、点击关闭。
- **多卡片平滑堆叠**：新通知自动把旧卡片平滑顶起（`CubicEase EaseOut`），最多同时显示 5 条，每张卡片独立倒计时。
- **类 Android 剪贴板编辑器**：点击剪贴板卡片即可弹出极简编辑窗口（`完成` / `Ctrl+Enter` 写回剪贴板，`Esc` 取消），支持 **保存为 TXT** 并自动记住窗口大小。
- **MD3 通知与剪贴板历史**：**左键单击**（或右键）托盘图标即可打开全新 **MD3 风格** 通知记录窗口，支持带实时计数的圆角筛选标签、定制细圆角滚动条、悬停高亮卡片、一键复制（含「已复制」状态反馈）、编辑与清空；自动记住窗口大小（与编辑窗共用 `editor_state.json`），历史记录持久化保存在 `notify_history.json`（默认保留最近 200 条，重启脚本不丢失）。
- **柔和提示音**：附带温润短促的 `pixel_warm_soft.wav`，可在配置中独立开关或替换为任意 `.wav` 文件，托盘支持一键静音。
- **KDE Connect 增强（可选）**（手机端推荐 [Shizuku 版 KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku)）：
  - 自动接管 Windows 通知中心里的 [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) 手机通知并用 MD3 卡片弹出；
  - 右键文件「发送到 → 发送到手机」带状态卡片与流动进度条（含离线检测与报错常驻）。
- **真正零黑框后台启动**：通过 `wscript.exe` + `run_hidden.vbs` 启动，避免 Windows 11 Terminal 闪窗。
- **专属 MD3 托盘与窗口图标**：内置高分屏优化的多尺寸 `app_icon.ico`，任务栏、托盘、通知记录与剪贴板编辑窗统一显示清晰图标。

## 环境要求

- Windows 10 / 11（使用系统自带的 **PowerShell 5.1 + WPF**，无需安装额外运行库）
- *可选*：如需手机通知转发、跨端剪贴板同步和右键发送文件，请安装[电脑端 KDE Connect](https://github.com/KDE/kdeconnect-kde)与手机端 **[Shizuku 版 KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku)**（推荐，支持 Android 10+ 后台剪贴板同步）并完成配对（并确保 Windows 通知中心允许[KDE Connect](https://github.com/KDE/kdeconnect-kde)通知）。

## 安装方式

### 方式一：安装包（推荐）
前往 [Releases](https://github.com/fantasy467/md3-notify-windows/releases) 下载最新的 `MD3Notify-Setup-vX.Y.exe`，双击安装即可：
- 默认安装到 `%LOCALAPPDATA%\MD3Notify`（**无需管理员权限**）。
- **覆盖升级**时自动先停止旧进程，并完整保留你的 `md3_config.json`、`notify_history.json` 和 `editor_state.json`。
- 自动添加开机自启与右键「发送到手机」，安装完成自动后台启动。
- 可直接在 Windows **设置 → 应用** 中一键卸载。

### 方式二：免安装压缩包（脚本版）

1. 将本项目解压到任意固定目录（例如 `D:\MD3Notify`）。
2. **双击运行 `一键安装.bat`**（会自动创建配置文件、识别已配对的 [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) 手机、添加开机自启与右键「发送到手机」，并立即静默启动）。

> 即使安装时手机没在线或还没装 [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) 也没关系——以后首次右键「发送到 → 发送到手机」时，脚本会**自动识别在线设备**并记住；如果同时有多台手机在线（且未固定默认设备或原设备离线），会弹出 **MD3 选择手机卡片** 供点选，并支持勾选「设为默认设备」。

## 配置说明（`md3_config.json`）

安装脚本会自动从 `md3_config.example.json` 生成 `md3_config.json`，所有字段均附带中文 `_说明_` 备注，直接用记事本编辑即可。修改后右键托盘图标点击 **「重启脚本」** 生效（`send_to_phone.ps1` 每次发送时即时读取）。

| 参数 | 说明 | 默认值 |
| --- | --- | --- |
| `CardPosition` | `BottomRight` / `TopRight` / `TopCenter` | `"BottomRight"` |
| `TopOffsetPx` | 顶部模式距屏幕上边缘像素 | `42` |
| `EdgeOffsetPx` | 贴边微调偏移像素 | `6` |
| `ClipDisplayMs` | 剪贴板卡片停留时长（毫秒） | `1500` |
| `NotifDisplayMs` | 手机通知卡片停留时长（毫秒） | `3000` |
| `SendSuccessMs` | 发送文件成功卡片停留时长（毫秒） | `2600` |
| `CornerRadius` | 卡片圆角半径 | `20` |
| `NotifSoundEnabled` | 手机通知提示音开关 | `true` |
| `ClipSoundEnabled` | 剪贴板提示音开关 | `false` |
| `NotifSoundFile` | 相对文件名或 `.wav` 完整路径（留空用系统默认） | `"pixel_warm_soft.wav"` |
| `DeviceId` | [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) 设备 ID（可选） | `""` |
| `DeviceLabel` | 发送弹窗显示的设备名 | `"My Phone"` |

## 卸载

在项目目录运行：

```powershell
powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
```

然后右键系统托盘图标退出即可。

## 常见问题

- **[KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) 收不到 Google / Gemini 通知？**
  [KDE Connect Android 端](https://github.com/fantasy467/kdeconnect-android-shizuku) 默认把 `com.google.android.googlequicksearchbox` 列在黑名单里，即使勾选了「全部」也不会自动放行。在手机 **[KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) → 通知同步设置** 中搜索 `Google`，手动「取消勾选 → 再重新勾选」一次即可写入本地白名单。
- **为什么右键发送文件没有真实字节百分比？**
  `kdeconnect-cli --share` 将任务交给后台守护进程后即返回，不输出实时传输百分比；大文件的字节级进度请查看手机通知栏。

## License

MIT

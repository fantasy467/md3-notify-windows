# MD3 Notify (Rust) v__VERSION__

纯原生 Rust + Slint 1.19.1 + windows-rs 的 Windows 通知、手机投屏与文件工具；不使用 WebView2、Electron、Tauri 或 Qt。

## 安装包（完整版 / 精简版）

| 版本 | 文件 | 内置第三方工具 |
| --- | --- | --- |
| 完整版 | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | scrcpy __SCRCPY_VERSION__ + Syncthing __SYNCTHING_VERSION__（开箱即用） |
| 精简版 | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成；自动查找本机已安装的 scrcpy / Syncthing |

- 完整版安装到 `%LOCALAPPDATA%\MD3Notify`，内置 `scrcpy\scrcpy.exe` 与 `syncthing.exe`，托盘「外部工具 ▸ Syncthing / Sunshine」和「打开手机投屏」可直接使用。
- 精简版不附带第三方二进制，程序按「程序目录 → PATH → 常见位置」查找本机 scrcpy / Syncthing，也可在设置中手动指定路径。
- 两个版本共用同一 AppId 与安装目录，可覆盖升级或相互切换；从完整版换装精简版时会自动清理内置的 scrcpy / Syncthing。
- 升级前会自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，避免文件占用；不会删除同目录已有的 `md3_config.json`。
- 校验文件：`SHA256SUMS.txt`。第三方许可见安装目录 `scrcpy\LICENSE.txt` 与 `licenses\Syncthing-LICENSE.txt`。

## 主要功能

- 原生 MD3E 界面：单窗口 Toast 堆叠动画、5 标签页设置窗口、按需通知历史窗口、剪贴板编辑窗、关机倒计时悬浮胶囊。
- 剪贴板事件监听、WinRT 系统通知监听、文件夹监控（PixPin 等临时文件去重）。
- 多设备 scrcpy 独立实例同时投屏与位置记忆、全局热键显隐、托盘按设备启动投屏。
- Syncthing / Sunshine 轻量托管（外部工具菜单）、零黑框「发送到手机」异步进度卡片。
- 跟随系统界面字体（兼容 noMeiryoUI，DirectWrite GDI Interop 解析字体族名与字重）。

## 系统要求

- Windows 10 1809+ / Windows 11（x64）
- 完整版已集成 scrcpy 与 Syncthing；精简版可按需自备，也可不安装（仅使用通知 / 剪贴板等功能）。

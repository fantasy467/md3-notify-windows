# MD3 Notify v__VERSION__

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- 新增「内置 KDE Connect（实验）」：在「设置 → KDE Connect」开启后，MD3 Notify 用纯 Rust 直接与手机官方 KDE Connect App 通信，无需安装官方 KDE Connect 桌面版，也不再需要常驻 Qt / DBus 进程。
- 支持接收手机通知并在 MD3 通知卡片中展示、手机→电脑剪贴板同步、接收手机分享的文件并弹出文件卡片（保存到 `%LOCALAPPDATA%\MD3Notify\kde\received\`）。
- 首次开启会自动发现手机并向手机发起配对请求，在手机上点接受即可；已配对设备后续自动重连。
- 注意：启用内置 KDE Connect 前请先退出官方 KDE Connect 桌面版，避免占用 UDP 1716；文件发送到手机目前仍走原 `kdeconnect-cli` 通道（与官方桌面版配合），内置通道的发文件与完整版移除官方安装包会在后续版本切换。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | 集成 scrcpy __SCRCPY_VERSION__（win64 便携版）+ Syncthing __SYNCTHING_VERSION__（windows-amd64），并附带 KDE Connect __KDECONNECT_VERSION__ 离线安装包（可选安装；约 600 MB 为磁盘占用，常驻仅 3 个小进程） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试（含 KDE Connect 静默安装验收）。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v__VERSION__.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v__VERSION__.exe
```

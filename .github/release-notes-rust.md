# MD3 Notify v2.9.0

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **完整版不再附带官方 KDE Connect 离线安装包**：安装包从 v2.8.0 的 **127.9 MB** 降到 **30.05 MB（省约 98 MB）**；实际磁盘更是不用再装约 **566 MB** 的官方 KDE Connect 桌面端（Qt / KDE / DBus 套件），新安装也不会再装会自启动的 KDE Connect。
- **用 Rust 重写了 KDE Connect 桌面端**：内置协议实现直接与手机官方 KDE Connect App 通信，支持手机通知卡片、手机→电脑剪贴板同步、接收手机文件；常驻进程 **0 个额外进程**（官方桌面端是 kdeconnectd / kdeconnect-indicator / dbus-daemon 3 个常驻进程），少 1 个自启软件和托盘图标。
- **「发送到手机」接入内置 KDE Connect**：在设置页开启内置服务并连接手机后，右键「发送到 → 发送到手机」会直接通过内置通道发文件，并显示发送进度/结果卡片；未启用内置服务时仍自动回退到 `kdeconnect-cli`。
- **内置 Syncthing 管理，不再需要 SyncTrayzor**：传统装法要另下 SyncTrayzor 便携包 92.6 MB、解压约 227 MB；MD3 Notify 只需内置的 `syncthing.exe`（35 MB，已包含在 30 MB 完整版安装包里），省约 **190 MB 磁盘**、少 1 个自启托盘软件；scrcpy（安装包 11.6 MB / 解压 26 MB）同样已内置完整版。
- **整体优势**：对比“官方 KDE Connect + SyncTrayzor + scrcpy + 精简版 MD3 Notify”分开装（安装包合计约 212.7 MB、实际磁盘约 843 MB、3 个自启/托盘软件），v2.9.0 完整版单个 30.05 MB 安装包、实际占用约 86 MB、只剩 1 个自启/托盘软件——**少下载约 182 MB、少占约 750 MB 磁盘、少 2 个自启软件和 2 个托盘图标**。
- 内置 KDE Connect 与官方 KDE Connect 桌面版二选一（避免同时占用 UDP 1716）。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.9.0.exe` | 30.05 MB；集成 scrcpy v5.2（win64 便携版）+ Syncthing v2.2.0（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.9.0.exe` | 10.6 MB；不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v2.9.0.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v2.9.0.exe
```

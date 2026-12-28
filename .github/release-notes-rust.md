# MD3 Notify v__VERSION__

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **完整版不再附带官方 KDE Connect 离线安装包**：安装包体积从约 128 MB 回到约 30 MB，新安装也不会再自动安装会自启动的 KDE Connect 桌面端；之前装过的可以自行卸载。
- **「发送到手机」接入内置 KDE Connect**：在设置页开启内置服务并连接手机后，右键「发送到 → 发送到手机」会直接通过内置通道发文件，并显示发送进度/结果卡片；未启用内置服务时仍自动回退到 `kdeconnect-cli`。
- 内置 KDE Connect 继续负责手机通知卡片、手机→电脑剪贴板同步、接收手机文件并弹出文件卡片；设置页保留外部 `kdeconnect-cli` 设备列表作为回退。
- 内置 KDE Connect 与官方 KDE Connect 桌面版二选一（避免同时占用 UDP 1716）。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | 集成 scrcpy __SCRCPY_VERSION__（win64 便携版）+ Syncthing __SYNCTHING_VERSION__（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v__VERSION__.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v__VERSION__.exe
```

# MD3 Notify v__VERSION__

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- 优化完整版安装向导中 KDE Connect 选项的说明：明确约 600 MB 是**磁盘安装占用**，后台常驻只有 `dbus-daemon`、`kdeconnectd`、`kdeconnect-indicator` 3 个小进程，内存占用很低，不再只写「约占用 600 MB」。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | 集成 scrcpy __SCRCPY_VERSION__（win64 便携版）+ Syncthing __SYNCTHING_VERSION__（windows-amd64），并附带 KDE Connect __KDECONNECT_VERSION__ 离线安装包（可选安装；约 600 MB 为磁盘占用，常驻仅 3 个小进程；Rust 内置 KDE 协议完成后可省去该组件） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- **KDE 协议正在用 Rust 重写并内置到软件本体**：完成后不再需要随完整版附带或单独安装约 600 MB 的官方 KDE Connect 桌面端，这部分磁盘占用差不多都能省下来；手机端仍安装 KDE Connect App。当前完整版仍附带官方离线安装包作为过渡。
- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试（含 KDE Connect 静默安装验收）。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v__VERSION__.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v__VERSION__.exe
```

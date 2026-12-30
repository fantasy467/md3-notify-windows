# MD3 Notify v2.14.0

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **内置 KDE Connect 支持手机「运行命令（RunCommand）」插件**：
  - 在设置 → `KDE Connect` 中开启「允许手机运行电脑命令」并保存后，内置服务自动重启，向手机广播 RunCommand 能力；手机 KDE Connect 的「运行命令」插件不再提示“此设备没有启用运行命令插件”。
  - 电脑端用多行「名称=命令」维护白名单（默认附带：锁屏、打开记事本、打开计算器、打开资源管理器），支持 `#` 注释与全角 `＝`，无效行忽略。
  - 支持命令列表下发、执行中/实时输出（stdout/stderr，最多 5 行一批）/结束状态回传、`stop` 终止；连接/配对成功后主动下发命令列表。
  - 安全默认：开关默认关闭；仅接受已配对设备请求；只执行白名单里的 key，不接受手机端任意命令或新增命令（`canAddCommand=false`）。
- KDE 教程提示与 README / 英文 README 同步补充 RunCommand 说明。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.14.0.exe` | 集成 scrcpy v5.2（win64 便携版）+ Syncthing v2.2.0（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.14.0.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v2.14.0.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v2.14.0.exe
```

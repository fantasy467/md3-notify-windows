# MD3 Notify v2.15.0

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **RunCommand 默认远程命令扩充到21条**（原4条保留，开关仍默认关闭）：
  - 电源与会话：锁屏、立即关机、10分钟后关机、30分钟后关机、60分钟后关机、取消定时关机、重启电脑、注销当前用户、睡眠；
  - 常用工具：打开记事本、计算器、资源管理器、画图、任务管理器、控制面板、Windows 设置、下载文件夹、桌面文件夹、截图（框选）、PowerShell、命令提示符。
- **旧配置自动补齐**：升级后首次启动自动把新增预设命令追加到已有命令列表，保留你已有/自定义的命令以及此前删掉的旧预设命令；手机重连后在「运行命令」页面即可看到新列表。
- **说明**：关机、重启、注销与定时关机使用 Windows 自带 `shutdown` 命令，执行效果受系统权限与未保存文档阻止影响；「睡眠」受系统休眠设置影响，开启休眠时可能进入休眠。
- README / 英文 README 同步更新默认命令说明。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.15.0.exe` | 集成 scrcpy v5.2（win64 便携版）+ Syncthing v2.2.0（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.15.0.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v2.15.0.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v2.15.0.exe
```

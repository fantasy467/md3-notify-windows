# MD3 Notify v2.10.0

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **三页新手引导**：`投屏`、`Syncthing`、`KDE Connect` 页顶新增加编号步骤的「第一次用？」引导卡，新用户不用翻教程就知道要先装什么、开什么、怎么配对；投屏页补充无线调试/连接检查提示，Syncthing 页补充手机端安装与配对步骤，KDE 页补充手机端安装与配对流程。
- **重做内置 KDE Connect 设置页**：
  - 内置服务：启用开关、自动接受手机配对、**电脑→手机剪贴板同步（可关）**、电脑设备名、运行状态与一键重启。
  - 配对与设备：**待确认配对请求列表（接受 / 拒绝）**、**已配对设备列表（设为发送目标 / 取消配对）**、**手动 IP 探测**（同一 Wi-Fi 广播找不到手机时直接填 IP）、接收文件目录与打开目录、打开日志。
  - 旧的外部 `kdeconnect-cli` 配置（设备下拉、CLI 路径、发送快捷方式）收进默认折叠的「高级 / 回退」分组，不再干扰内置用户。
  - 修复配对请求提示文案方向；重启服务端口被占时提示退出/卸载官方 KDE Connect。
- **发文件可选目标设备**：多台已配对设备时按设置的发送目标发送，不再随机落到第一台。
- 仍保留 v2.9.0 的体积与自启优势：单个完整版 30.05 MB（不再附带 97.9 MB 官方 KDE 安装包、不装约 566 MB Qt/KDE 桌面套件），不增加额外 KDE 常驻进程和自启项。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.10.0.exe` | 集成 scrcpy v5.2（win64 便携版）+ Syncthing v2.2.0（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.10.0.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v2.10.0.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v2.10.0.exe
```

# MD3 Notify v2.13.0

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **手机通知动作按钮改到右侧**：通知卡片底部的操作按钮（如「关闭」「回复」等）改为右对齐；多个按钮时在同一行靠右并排，按钮最大宽度按数量自动均分并省略过长标签，避免窄卡片溢出。
- **新手教程卡片支持折叠并记住状态**：设置页「投屏」「KDE Connect」「Syncthing」三张「第一次用？」教程卡点击标题栏即可收起/展开；折叠状态立即写入 `md3_config.json`，下次打开设置页保持收起，不会自动展开，需要时点「展开」即可。
- **KDE Connect 教程补充说明**：手机版 KDE Connect 自身发出的通知会被安卓端 App 跳过，不会发送到电脑；电脑端没有屏蔽这类通知，如需同步需修改手机端 KDE Connect。
- **README / 英文 README** 同步更新教程折叠说明。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.13.0.exe` | 集成 scrcpy v5.2（win64 便携版）+ Syncthing v2.2.0（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.13.0.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v2.13.0.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v2.13.0.exe
```

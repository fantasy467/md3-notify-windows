# MD3 Notify v2.12.0

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **关于页新增「检查更新」**：点击后通过 Windows 自带 WinHTTP 请求 GitHub Releases latest API，自动忽略草稿/预发布版本并比较版本号：
  - 已是最新版本时显示当前版本提示；
  - 发现新版本时显示版本号，并提供「前往下载」按钮打开对应的 GitHub Release 页面（不自动下载、不自动安装）。
- **GitHub Releases 入口**：关于页新增「打开 Releases」按钮，可直接查看历史版本与完整更新日志。
- **修正第三方许可声明回退链接**：当安装目录缺少 `THIRD_PARTY_NOTICES.md` 时，回退地址从旧开发分支改为 `main` 分支。
- **README / 英文 README** 同步更新关于页说明；保留内置 Rust KDE Connect、内置 Syncthing 在安装包、实际磁盘与自启软件方面的节省说明。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.12.0.exe` | 集成 scrcpy v5.2（win64 便携版）+ Syncthing v2.2.0（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.12.0.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v2.12.0.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v2.12.0.exe
```

# MD3 Notify v__VERSION__

纯原生 Rust + Slint 重写的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.en.md)。

## 本版更新

- **Syncthing `.stfolder` 防误删保护**：自动为已配置文件夹的 `.stfolder` 补齐 Windows「隐藏 + 系统」属性（原生 `GetFileAttributesW` / `SetFileAttributesW`，不调用 `attrib.exe`，已具备属性时跳过）；新增/编辑文件夹或接受共享文件夹成功后立即补建并保护标记，刷新文件夹列表时也会静默检查。
- **异常原因展示与一键恢复标记**：Syncthing 文件夹卡片直接显示 `/rest/db/status` 的 `error` 简短原因；遇到 `folder marker missing` 或本地 `.stfolder` 缺失时显示「恢复标记」按钮，一键重建标记、补齐隐藏/系统属性并自动触发 `/rest/db/scan` 重扫。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | 集成 scrcpy __SCRCPY_VERSION__（win64 便携版）+ Syncthing __SYNCTHING_VERSION__（windows-amd64） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v__VERSION__.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v__VERSION__.exe
```

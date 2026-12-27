# MD3 Notify v__VERSION__

纯原生 Rust + Slint 重写的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.md)。

## 本版更新

- **修复 scrcpy 投屏窗口位置异常**：此前多开几次投屏后窗口会越来越靠上，标题栏/顶部操作栏被屏幕边缘遮住，甚至无法拖动或关闭窗口，只能 Alt+F4。
- **修正位置保存坐标语义**：scrcpy/SDL 的 `--window-x/--window-y` 使用客户区左上角坐标，旧版保存的是 `GetWindowRect` 外框左上角坐标，导致每次恢复都向上累计偏移约一个标题栏高度；现改为通过 `ClientToScreen` 采集客户区坐标，反复打开/关闭后位置保持稳定。
- **恢复窗口时自动保证可操作**：启动前将保存的位置夹紧到对应显示器工作区内，确保标题栏和关闭按钮可见；过宽窗口按比例收窄，运行中若窗口被异常移到屏幕外也会自动拉回。
- **避免保存异常窗口状态**：隐藏、最小化、最大化及全屏窗口不再写入窗口位置记录；旧配置里已偏移的坐标会自动纠正并迁移为新坐标。
- **改善位置记忆稳定性**：修复偏移后偶发回退居中造成的“有时记住、有时记不住”现象，多台设备可分别稳定记住上次位置。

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

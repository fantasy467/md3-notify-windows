# MD3 Notify v__VERSION__

纯原生 Rust + Slint 重写的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.en.md)。

## 本版更新

- **修复两态通知卡片位置跳动**：发送中 → 发送成功/失败、投屏正在启动 → 已显示/已隐藏/启动失败/未找到 scrcpy.exe 等原地替换卡片，统一固定为两行内容高度并在卡片内垂直居中，状态切换前后矩形与位置完全一致。
- **修正卡片高度估算**：按实际可用文字宽度与字号计算高度，消除首帧与状态切换时的高度误差导致的上下位移。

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

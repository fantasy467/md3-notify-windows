# MD3 Notify __VERSION__

纯原生 Rust + Slint 1.19.1 + windows-rs 桌面通知工具（无 PowerShell / WPF / WebView2 / Electron / Tauri / Qt）。完整功能与架构说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.md)。

## 本版更新

- **关机倒计时胶囊**：预警态图标改用 `Theme.error`，单色系主题下也能明显区分；倒计时数字显式指定 `monospace`，秒数变化不再抖动。
- **下拉选择（Select）**：箭头展开时 `0° -> 180°` 旋转（200ms）；接入 `Theme.menu-open-scale`（0.85 -> 1）缩放与淡入，退出前播放 100ms 淡出；超过 8 项支持 `Flickable` 滚动并回到顶部；触发器补充键盘焦点环。
- **标签栏**：按压态改回 `Theme.state-pressed`（0.10）；Tab 焦点环改为 `0px` 直角，不再套用卡片圆角。
- **按钮与输入框**：Elevated 按钮阴影偏移与模糊同步 100ms 过渡；历史搜索框边框 100ms 过渡；输入框占位文字仅在文本为空时显示；Syncthing 本地保存路径「浏览...」按钮宽统一为 60px。
- **清理过期注释**：修正 `toast.slint`/`toast.rs` 的 `16ms`/`32px` 旧描述，以及 `switch.slint`、`text_field.slint`、`shutdown_pill.slint` 中过期色值说明。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | 集成 scrcpy __SCRCPY_VERSION__（win64 便携版）+ Syncthing __SYNCTHING_VERSION__（windows-amd64） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`；保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。
- 从 1.x PowerShell 版升级：建议先卸载旧版再安装；旧版配置与历史文件保持兼容。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v__VERSION__.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v__VERSION__.exe
```

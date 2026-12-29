# MD3 Notify v2.11.0

纯原生 Rust + Slint 的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/main/README.en.md)。

## 本版更新

- **KDE 通知交互补齐**：
  - 通知卡底部显示手机通知自带的**动作按钮**（最多两个），点击直接向手机发送 `kdeconnect.notification.action`；
  - 可回复通知（带 `requestReplyId`）提供「**回复**」按钮，打开独立回复窗，Ctrl+Enter 发送 `kdeconnect.notification.reply`，不打开投屏也能直接回消息；
  - 手机清除通知（`isCancel`）时电脑端对应通知卡同步撤回；
  - 手机分享的文字 / 链接弹出卡片：文字点击复制，链接点击用默认浏览器打开，并写入历史记录。
- **文件发送进度可见**：发送到手机的加载卡片标题实时显示百分比（约每 2 秒原地刷新，不闪烁），完成后原地变为成功/失败卡片。
- **Syncthing 配对与删除策略**：
  - 本机 Device ID 新增「**二维码**」按钮，弹窗展示本地生成的二维码，手机 Syncthing 扫码即可添加电脑；
  - 文件夹编辑新增「**忽略删除（ignoreDelete）**」开关（极速预设固定关闭），不用再进 Web 管理页高级设置；引导文案同步更新。
- **README / 英文 README** 同步补充以上说明；保留内置 Rust KDE、内置 Syncthing 相比分开安装的安装包体积、实际磁盘与自启软件节省说明。
- 依赖升级：新增纯 Rust `qrcode`（关闭默认特性，仅生成位图，不引入 `image` 依赖）。

## 安装包

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v2.11.0.exe` | 集成 scrcpy v5.2（win64 便携版）+ Syncthing v2.2.0（windows-amd64），内置 Rust KDE Connect（设置页开启） |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v2.11.0.exe` | 不集成第三方工具，自动查找本机 scrcpy / Syncthing / KDE Connect，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限；完整版与精简版共用 AppId 与安装目录，可直接覆盖升级或互相切换。
- 覆盖升级自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，保留 `md3_config.json` 与 `notify_history.json`。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试。

## 校验

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v2.11.0.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v2.11.0.exe
```

# MD3 Notify v__VERSION__

原生 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.md)。

## 本版更新

- **设置界面重构**：改为左侧分组导航（投屏与画面 / 通知与系统 / 扩展服务共 7 个分类），原「画质与控制」拆分为「画质与音频」和「窗口与控制」；各页分组重新命名归类，分组标题位于纯白圆角卡片外、具体设置项位于卡片内。
- **统一设置排版**：所有开关统一靠右；缩短数值、端口、字号等短输入框宽度，长路径与命令行保持自适应；未填写占位符和设置说明统一改用更浅提示色，与已填写内容区分更明显。
- **通知卡片主题化**：普通通知卡片背景改用当前主题的页面背景色（`Theme.page-bg`），成功/错误卡片保留绿/红状态色；新增「通知字号」设置（10–24 px）。
- **长手机通知完整显示**：系统/手机通知标题最多 2 行、正文最多 12 行，正文截断由 360 字放宽到 1200 字，并提高卡片高度预留。
- **通知开关集中管理**：各来源（手机、Telegram、AyuGram、SyncTrayzor、剪贴板、文件夹监控、文件传送、其它应用）统一收进「通知卡片 → 来源开关、时长与音效」，每项带独立开关、秒制停留时长与音效；全局静音、文件传送通知开关及发送音效也统一到此分组，移除其它页面的重复开关。
- **24 种提示音预设**：重制并新增带自然尾音的单/双音节原创提示音（单音·叮/咚/嘀/嗒/嘟/啵/铃/晶/木/云，双音·清亮/柔和/明快/沉稳/水韵/星辉），支持选择后自动试听。
- **通知卡片交互修复**：修复通知窗口透明区域阻挡底层软件操作的问题，改为分层 + 动态 `WS_EX_TRANSPARENT` 跨进程点击穿透；未投屏时点击手机通知会自动拉起 scrcpy 并打开投屏窗口。
- **TXT 编辑器与文件关联**：新增「剪贴板与 TXT 文件」设置，可将 MD3 Notify 注册为 Windows 默认 TXT 查看器/编辑器；从其它途径打开 `.txt` 会进入独立文本编辑模式，支持 `--edit-txt`、UTF-8/16/ANSI 读取、`Ctrl+Enter` 保存与 UTF-8 BOM 写回；剪贴板通知点击行为新增「默认 TXT 打开」。
- **细节优化**：关机胶囊定位、等宽倒计时与预警色修复；下拉选择箭头旋转/缩放/超 8 项滚动；剪贴板、发送进度、通知卡片等控件间距与过渡统一。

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
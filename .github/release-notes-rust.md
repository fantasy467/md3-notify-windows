# MD3 Notify v__VERSION__

纯原生 Rust + Slint 重写的 Windows 通知、剪贴板、TXT 编辑、手机投屏与跨设备效率工具。功能介绍与使用说明见 [README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.md) / [English README](https://github.com/fantasy467/md3-notify-windows/blob/feat/rust-rewrite/README.en.md)。

## 本版更新

- **渲染与清晰度升级**：默认切换为 `winit + Skia` 硬件加速抗锯齿渲染，并启用 Per-Monitor DPI v2 感知，125%/150% 等多屏缩放比例下文字、开关圆角、按钮与 SVG 图标更清晰锐利，不再被系统拉伸发糊。
- **全新交互动效引擎**：移植 CirrusMusic 闭式解析弹簧到 Rust，设置页开关改为 `selection / position / handle` 三弹簧驱动，连续快速点击保留速度、丝滑不跳变；弹簧空闲时自动停表，保持低占用。
- **官方 7 形状加载指示器**：文件发送中 / 同步加载态改用 m3shapes 官方 7 形状（SoftBurst → Cookie9Sided → Pentagon → Pill → Sunny → Cookie4Sided → Oval）平滑变形 + 旋转，关闭动画时保留静态官方形状。
- **统一 Material 3 Expressive 交互反馈**：按钮、下拉、标签、历史列表、通知卡片与设置项统一圆角裁切 StateLayer 与 Ripple；连接按钮组按压微扩；下拉箭头旋转、菜单缩放淡入与滚动补齐；搜索框、焦点环、占位符与阴影过渡细节修复。
- **开关开/关配色修正**：关态为浅色轨道 + 深灰滑块 + 2px 描边，开态为主题色轨道 + 白色滑块 + 无描边。
- **噪声与资源优化**：透明 Toast / 关机胶囊统一为极轻单层阴影；弹簧与加载动画空闲自动停表。
- **文档重写**：README 重写为产品说明并补齐英文版，新增 CirrusMusic / m3shapes 第三方许可声明。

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

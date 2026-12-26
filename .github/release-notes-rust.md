# MD3 Notify __VERSION__ — 纯原生 Rust 重写

这是 MD3 Notify 自发布以来最大的一次升级：整个应用已从 **PowerShell 5.1 + WPF** 彻底重写为 **纯原生 Rust + Slint 1.19.1 + windows-rs**。它不是旧脚本的补丁版本，而是一次架构级重生——不依赖 PowerShell、WPF、WebView2、Tauri、Electron 或 Qt，启动更快、常驻更轻、体积更小，界面与交互全面对齐 Material Design 3 Expressive（MD3E）。

## 为什么 Rust 重写意义重大

- **彻底摆脱 PowerShell / WPF 运行时**：不再启动 PowerShell、加载 WPF 程序集或解析庞大的 `.ps1` 脚本；核心只有一个原生 `md3-notify.exe`（约14.3MB）与图标、提示音等少量资源。
- **纯原生 Rust 架构**：单一 bin 可执行文件，核心功能按模块拆分：`clipboard_watch`（剪贴板事件）、`notif_watch`（WinRT 通知）、`folder_watch`（目录监控）、`scrcpy`（多设备投屏）、`send_to_phone`（KDE Connect 发送）、`syncthing` / `syncthing_api`（外部工具托管与 REST 直连）、`sunshine`、`shutdown`（定时关机）、`system_font`（系统字体）、`theme`（主题与 Win32 窗口增强）。
- **原生 Win32 / WinRT / COM / DirectWrite**：窗口置顶与无焦点浮层、任务栏隐藏、DWM 原生圆角、WinRT 通知监听、剪贴板监听、目录监控、全局热键、DirectWrite 字体解析全部直接调用 Windows API；后台进程统一 `CREATE_NO_WINDOW`，不再闪黑框。
- **低内存与按需加载**：设置、通知历史、关机胶囊按需创建、关闭销毁；编辑窗口为首次秒开保留隐藏预建，并在预建/关闭后调用 `SetProcessWorkingSetSize(-1, -1)` 回收冷工作集；窗口图标按 DPI 尺寸缓存复用，避免重复加载句柄泄漏；常驻内存目标10–35MB。
- **原生 MD3E 界面与动效**：颜色、圆角、间距、字阶、StateLayer、阴影与 Motion 曲线集中在 `ui/theme/tokens.slint`；通知栈由单一透明顶层窗口承载，Rust 8ms 显式指数阻尼缓动与 Slint 属性直接绑定，高刷屏同样顺滑；Tabs 指示条、Switch、Button、Copy、Select、关机胶囊全部使用 Slint 原生动画。
- **完整源码可维护**：Slint 组件集中在 `ui/components/`，主题 Token 集中在 `ui/theme/`，业务逻辑在 `src/`；CI 使用 `windows-latest` 并保持0编译警告。

## 本版（v__VERSION__）更新亮点

本次 v2.5.0 是一轮面向日常手感的 **UI 与动效细节精修**，不改变业务逻辑与已验收清晰的系统字体渲染核心：

- **关机倒计时胶囊更醒目、不抖动**：预警态图标由单色主题下与主色相同的 `Theme.tertiary` 改为 `Theme.error`，云海蓝等主题下也能一眼看出预警变化；倒计时文本显式使用 `monospace` 等宽字体族，秒数跳动时宽度不再轻微抖动。
- **下拉选择（Select）完整交互**：展开时 `chevron-down` 箭头播放 `0° -> 180°` 旋转（`200ms`）；菜单接入 `Theme.menu-open-scale`（`0.85 -> 1`）缩放与淡入，退出先播放 `100ms` 淡出再真正 `close()`；选项超过 8 项时用 `Flickable` 包裹，可滚轮/拖动滚动且重新展开回到顶部；触发器挂载 `MdFocusRing`，仅键盘 Tab 导航时显示焦点环。
- **标签栏与焦点环修正**：Tab 按压态 StateLayer 由过重的 `Theme.state-dragged`（0.16）改回 `Theme.state-pressed`（0.10）；Tab 焦点环圆角由套用卡片圆角（17px）改为 0px 直角，贴合 Tab 本体不再突兀。
- **按钮与输入框细节**：Elevated 按钮的 `drop-shadow-offset-y` 补齐 `100ms` 过渡并与模糊同步；历史搜索框 `border-color` 增加 `100ms` 过渡；输入框占位文字改为仅在文本为空时显示，聚焦但尚未输入时不会立刻消失；Syncthing 本地保存路径「浏览...」按钮宽由 64px 统一为 60px，与 scrcpy.exe / adb.exe 行严格对齐。
- **清理过期注释**：同步修正 `toast.slint`/`toast.rs` 的 `16ms`/`32px` 旧描述、`switch.slint` 轨道颜色、`text_field.slint` 的 `field-bg` 色值及 `shutdown_pill.slint` 的深色底色说明。

## v2.4.0 里程碑：剪贴板编辑窗滚动修复 + 字体适配规范 v2.0 收尾

- **剪贴板编辑窗长文本可滚动**（`ui/editor.slint`）：多行 `TextInput` 放入 `ScrollView`，`content-height = max(visible-height, preferred-height)`；长文本不再把底部「取消 / 保存为 TXT / 保存并复制」按钮挤出窗口，鼠标滚轮与滚动条均可滚到文末；光标移动时自动滚动跟随，每次重新打开自动回到文本顶部。
- **字体适配规范 v2.0 收尾补齐**：全仓 `ui/**/*.slint` 审计确认硬编码 `font-family:` 0 处（5 个顶层窗口统一 `default-font-family: Theme.font-family` 继承）、硬编码 `font-weight:` 0 处；将 `tabs.slint` / `settings.slint` 中共 11 处（22 个赋值）的 `type-weight` / `type-emph-weight` / `label-weight` 字面量 400/500 全部改为对应 `Theme.type-*-weight` token，确保标签栏、设置分组标题、副文案、Tooltip、确认弹窗等全部受 `max(原字重, Theme.font-weight-floor)` 抬升。
- **非整百字重量化**（`src/system_font.rs`）：`Theme.font-weight-floor` 注入前把非整百值四舍五入到最近标准百位阶梯（`550..=649 -> 600`、`650..=749 -> 700`，钳制 `100..=900`），规避 Slint 1.19.1 `femtovg + shared-parley + fontique` 在静态字重家族上对 `603` 等非整百值静默跳到 700 的风险；`raw_lf_weight` 与 `resolved_weight` 日志仍保留原始值。
- **字体诊断日志新增渲染层观测**（`system_font.log`）：新增 `renderer="winit-femtovg|winit-software|…"` 与 `text_antialias_mode="slint_default"`；不修改已验收清晰的 Slint 渲染后端与默认文本栅格化链路。
- **编译警告清零**：修复 `theme_presets.rs` 中 `name_zh` 字段未读取告警，保持 `windows-latest` CI 与发布构建 Rust 0 警告。

## v2.3.0 里程碑：官方 M3E 图标 + 体积 / 内存 / 流畅度

- **图标全部改用官方 M3E / Material Symbols Rounded 素材**：软件内 17 个图标（复制、关闭、剪贴板、通知、文件夹、定时、错误、勾选、下拉、搜索、应用、文件、投屏、调节、链接、发送、手机）全部采用官方 filled 矢量路径，**只内嵌实际使用的 17 条 path，不打包整套素材包或图标字体**；应用/任务栏/托盘图标用官方 `notifications` filled 铃铛字形重新合成，提供 16–256 共 7 档清晰尺寸，保留蓝（默认）/ 黄（投屏中可见）/ 红（投屏中隐藏）三态配色。
- **体积再降约 12%**：Slint 改为显式最小 features（默认仅 `femtovg`，去除未使用的 software / accessibility / system-tray）并开启 fat LTO；`md3-notify.exe` 从 16,254,464 字节降至约 **14.3MB**（v2.4.0 为 14,336,512 字节，较 v2.2.2 下降约 12%）。需要省 GPU 驱动内存的软件渲染版本仍可按 README 的 `renderer-software` Cargo feature 单独构建。
- **内存与后台占用优化**：窗口 HICON 图标句柄缓存复用；托盘「投屏指定设备」的 `adb devices -l` 后台刷新间隔由 2 秒放宽到 10 秒，减少反复创建 adb.exe 进程带来的 CPU/内存毛刺；编辑窗隐藏、设置/历史窗销毁及通知卡片清空后回收冷工作集。
- **流畅度优化**：Toast 窗口不再逐帧写入未使用的 `target-y` / `target-opacity` 属性，每帧仅更新 `current-y` / `current-opacity`；显式缓动 tick 提升到 8ms（按真实 `Instant` dt 计算，适配 120Hz，收敛后立即停表、空闲 0 CPU）。scrcpy 窗口检测先按 SDL 窗口类名预过滤，仅对候选窗口调用 `OpenProcess`，消除每 250ms 对系统全部标题窗口反复查询进程名的隐性卡顿。
- **Syncthing 独立设置页（取代 SyncTrayzor 外壳）**：设置页内置完整 Syncthing 管理，直接连接本地 REST API，无需浏览器；详见下文「外部工具」。
- **scrcpy 能力补齐**：支持多设备并存投屏、固定码率 CBR 开关与全量常用参数、`--keep-active` 保持活跃、`--screen-off-timeout` 投屏时保持亮屏、按设备记住窗口位置；冷启动失败会捕获 `stderr` 弹出真实报错卡片。

## 安装包（完整版 / 精简版）

| 版本 | 文件 | 内置第三方工具 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | 最新官方 scrcpy __SCRCPY_VERSION__（win64 便携版）+ Syncthing __SYNCTHING_VERSION__（windows-amd64），开箱即用 |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成第三方工具；自动查找本机已安装的 scrcpy / Syncthing，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限，简体中文 Inno Setup 向导。
- **完整版**把 scrcpy 放到 `{app}\scrcpy\`（含 `scrcpy.exe`、`scrcpy-server`、`adb.exe` 与全部 DLL），把 `syncthing.exe` 放到 `{app}\syncthing.exe`，并附带第三方许可文件。
- **精简版**不附带任何第三方二进制，适合已安装 scrcpy / Syncthing，或只需要通知、剪贴板、历史与定时关机的用户。
- 两个版本共用同一 AppId 与安装目录，可直接覆盖升级或互相切换；从完整版换装精简版时自动清理内置的 `scrcpy\` 与 `syncthing.exe`。
- 覆盖升级前自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，避免文件占用；同目录已有 `md3_config.json`、`notify_history.json` 不会删除。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试，验证完整版内容齐全、精简版覆盖完整版后清理干净。

## 从 1.x PowerShell 版升级

1. 先退出并卸载旧版 **MD3 Notify for Windows（1.x PowerShell 版）**，避免旧脚本托盘与新版本同时常驻。
2. 安装任一 Rust 版本（完整版或精简版）；默认安装目录仍为 `%LOCALAPPDATA%\MD3Notify`，也可自行指定目录。
3. 旧版 `md3_config.json` 与 `notify_history.json` 保持兼容，可直接继续使用；`_说明_*` 注释键与未知字段会保留。旧版 `.ps1`、`.vbs`、字体文件不再需要。
4. 旧版 1.x 与 Rust 版 AppId 不同；若两个版本同时存在，Windows「设置 → 应用」里会显示两个卸载项，建议卸载旧版。

## 核心功能一览

### 1) MD3E 原生界面与通知卡片

- **官方 M3E 图标集**：`ui/components/icon.slint` 统一 icons，全部使用 Material Symbols Rounded filled 矢量路径，无自绘铃铛、无位图拉伸、无整套素材包负担；16–24px 及高 DPI 清晰锐利。
- **13套浅一档主题 + 深浅模式**：默认云海蓝；内置雾薰紫、莓果粉、珊瑚桃、琥珀杏、鼠尾草绿、薄荷青、雾天蓝、靛青蓝、丁香粉紫、抹茶橄榄、暖沙褐、极简黑白。Light 页面浅底 + 纯白卡片，Dark 统一深色卡片，悬浮层 Light `#FFFFFF` / Dark `#2B2930`（极简黑白 `#2A2A2D`），点击主题立即全局热生效并持久化。
- **纯白无框悬浮卡片**：零 1px 外框与分隔线，单层极轻阴影（静止 `offset-y 2 / blur 8`，Toast hover `offset-y 4 / blur 12`）；卡片基准宽 360px，高度随标题与最多2行正文自动撑开。
- **单窗口通知栈**：8 个固定常驻槽位由同一个透明无边框顶层窗口承载，卡片竖向等距排列（间距4px）；Rust 8ms tick 按真实 dt 做指数阻尼，实现自下而上滑入、连续来卡平滑上推、淡出收卡，绝不逐帧 `SetWindowPos`，也不做易裁切的缩放重叠。
- **悬停交互**：悬停暂停倒计时，阴影过渡至 hover 档，右上角 `×` 渐显；同类状态卡片支持 `replace_key` 原地平滑更新（如投屏显隐、发送中→成功/失败），不连堆刷屏。
- **点击动作**：文件夹卡片定位并选中文件；剪贴板卡片将完整正文写回剪贴板并抑制重复通知；通知卡片优先唤起来源应用或已有投屏窗口；`×` 仅关闭卡片。
- **绝不进任务栏 / Alt+Tab**：Toast 与关机胶囊绑定隐藏 owner 窗口，设置 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST`，配合 `ITaskbarList::DeleteTab` 与 `SW_SHOWNOACTIVATE`，不抢输入焦点。
- **多屏与 DPI 防裁切**：显示前读取目标显示器 `rcWork` 工作区并按 DPI 钳制位置。

### 2) 通知来源、历史与编辑器

- **剪贴板监听**：隐藏消息窗口 + `AddClipboardFormatListener` 事件驱动，忽略空文本与连续重复内容；复用停留时长/提示音设置并写入历史 `kind="clip"`。
- **WinRT 系统通知**：`UserNotificationListener` 后台线程监听，按 `WatchedApps` 同时匹配 `DisplayName` 与 `AppUserModelId`（兼容 KDE Connect / Telegram / AyuGram / SyncTrayzor）；权限或异常会提示并记日志；支持暂停其它通知、独立停留时长与提示音/自定义 `.wav`。
- **文件夹监控**：`ReadDirectoryChangesW` 监控新增文件，过滤常见临时文件与 `foo.png.随机后缀`（如 PixPin 临时截图）并延迟 250ms 确认，避免一张截图弹两条通知；文件夹通知归入「其它通知」类别，受对应停留时长与提示音控制。
- **通知历史窗口**：按需创建、关闭销毁；顶部整块可点击搜索框（`Esc` 或点空白失焦），严格 3 列列表（图标 / 弹性文本 / 右侧固定对齐 Copy 按钮）；点击剪贴板条目打开编辑窗，通知条目复制正文，文件夹条目定位文件；记住窗口位置大小并钳制在工作区；默认上限 50 条，可在设置调整。
- **剪贴板编辑窗**：预创建隐藏实例实现首次秒开，统一强制前台聚焦恢复；多行编辑、`Ctrl+Enter` 保存并复制、`Esc` 取消、**保存为 TXT**、记住窗口大小。
- **托盘「通知」子菜单**：查看通知记录、清空通知历史、暂停剪贴板通知、暂停其它通知、静音提示音、测试其它通知、测试发送文件动画；所有开关实时生效并写回配置。

### 3) scrcpy 多设备投屏

- **真正的多实例并存**：按 serial 维护独立 `scrcpy.exe` 实例，启动新设备不会踢掉其他设备的投屏；点击已运行设备恢复/置顶；退出主程序统一清理全部托管子进程。
- **托盘「投屏指定设备」**：后台异步读取 `adb devices -l`（10 秒低频刷新以减少资源占用），列出 USB / 无线设备与 `[主力机]` 标记；无设备显示禁用占位项；支持「连接时自动投屏」勾选。
- **左键托盘 / 全局热键（默认 `Alt+.`）秒显秒隐**：不断开投屏连接；托盘三态图标蓝（未投屏）/ 黄（投屏可见）/ 红（投屏隐藏）。
- **按设备记住窗口位置**：`ScrcpyWindowPositions` 自动保存并在下次启动带上 `--window-x/--window-y`。
- **稳健冷启动**：`ScrcpySerial` 非空时追加独立 `["-s", serial]` 参数，`ScrcpyArgs` 按命令行拆分逐项传参，`current_dir` 为 scrcpy 目录；捕获 `stderr`，启动后 3 秒内非 0 退出立即弹错误卡片并显示关键报错行。
- **完整参数面板**：覆盖 scrcpy 5.2 长选项（码率、编码器、渲染驱动、最大尺寸/帧率、音频、键鼠、窗口、输入法等），新增 CBR 固定码率开关（`--video-codec-options=bitrate-mode=2`）、`--keep-active` 保持活跃、`--screen-off-timeout` 投屏时保持亮屏等；纯空格窗口标题也可生效。

### 4) 零黑框「发送到手机」

- 原生 Rust 调用 `kdeconnect-cli`（UTF-8 + `CREATE_NO_WINDOW`），完全替代会闪黑框的 `.bat`；资源管理器右键 **发送到 → 发送到手机** 调用 `md3-notify.exe --send <file>`。
- 发送瞬间立即弹出常驻加载卡片（MD3E 加载指示器 + 文件名与大小），后台线程执行发送；完成后同一卡片原地过渡为绿色成功卡片或红色错误卡片，不伪造百分比。
- 设置页「KDE Connect」设备下拉切换到该页时才异步懒加载，兼容 Store 版 `WindowsApps` 路径。

### 5) 外部工具：Syncthing 独立设置页 / Sunshine

- 托盘统一 `外部工具` 子菜单，集中管理 `Syncthing` 与 `Sunshine`。
- **Syncthing 第 6 个标签页**：直连本地 Syncthing REST API（后台线程异步请求，不阻塞 UI），自动读取 `config.xml` 的 API Key 与监听地址，支持 `SyncthingApiKey` 覆盖；显示运行状态并提供启动/停止/重启/刷新/打开 Web 管理页；展示本机 Device ID 并一键复制；配置项含 `AutoStartSyncthing`、`SyncthingExePath`、`SyncthingHomeDir`（`--home`）、`SyncthingWebUrl`、`SyncthingApiKey`。
- **同步文件夹管理**：列表展示名称、Folder ID、本地路径、同步类型、实时状态（空闲/同步中/已暂停/异常）与共享设备；支持立即重扫、暂停/恢复、编辑、移除（二次确认，仅移出配置不删磁盘文件）；添加/编辑支持目录浏览、自动生成 Folder ID、同步类型与共享设备开关；默认套用「极速双向同步」预设（`type=sendreceive`、`fsWatcherEnabled=true`、`fsWatcherDelayS=1`、`ignoreDelete=false`、`versioning.type=""`），已有文件夹提供一键应用。
- **设备与待处理请求**：已配对设备实时在线/离线，支持新增/移除；待确认设备配对请求与待接收文件夹共享请求页内展示，支持一键接受（选定本地路径并套用极速预设）或忽略；手机端发起配对时本机 Device ID 卡片可复制。
- **Syncthing 托管**：静默启动/关闭本地现有 `syncthing.exe`（`--no-browser --no-console` + `CREATE_NO_WINDOW`），支持 `--home`，沿用原有配置与设备配对；Web 未就绪先尝试拉起并等待端口，失败弹出明确错误卡片；退出时优先 REST API 优雅关闭；自动查找程序目录、PATH、SyncTrayzor 常见目录；完整版内置 Syncthing，绝不删除用户数据目录。
- **Sunshine**：探测 `SunshineService` 状态（运行中/已停止/已暂停/切换中/未安装/未知），支持打开 Web 控制台与启动/停止/重启服务；仅点击服务控制时通过 `ShellExecuteW("runas")` 提权，主程序不常驻管理员权限。

### 6) 定时关机与倒计时悬浮胶囊

- 托盘「定时关机」子菜单：1 / 5 / 15 / 30分钟、1 / 2小时、立即关机（带确认框）、取消关机。
- 可拖动无边框悬浮胶囊实时显示倒计时并带取消按钮；托盘菜单标题同步剩余时间；最后60秒弹出提醒卡片；退出/重启/取消时清理干净，不遗留系统关机计划。

### 7) 6标签页 MD3 设置窗口与系统字体

- 按需创建、关闭销毁；支持拖动边缘缩放并记住大小，关闭后回收冷工作集；底部「取消 / 应用（生效不关窗）/ 保存（生效并关闭）」。
- `投屏` / `画质与控制` / `通知卡片` / `应用与跳转` / `KDE Connect` / `Syncthing` 6个标签页覆盖全部配置；监控目录多行输入框自动增高并支持原生文件夹选择框；ADB 设备自动刷新；开机自启与托盘双向同步（移动 exe 后自动校验修复旧路径）。
- **跟随系统界面字体（兼容 noMeiryoUI）**：默认关闭，开启后重启生效；读取完整 `LOGFONTW`，首选 DirectWrite 官方 `IDWriteGdiInterop::CreateFontFromLOGFONT` 解析族名与 `GetWeight()`，失败时遍历系统字体比对 `FULL_NAME` / `WIN32_FAMILY_NAMES + WIN32_SUBFAMILY_NAMES` / 去后缀家族名；优先注入 `en-US` 族名并同步抬升字重下限；每次启动写入 `system_font.log` 诊断日志。

## 相比 1.x 的行为与兼容说明

- **配置与历史文件兼容**：字段缺失自动使用默认值；`HistoryMaxItems` 默认 50（可在设置调整）；旧配置里 `SyncTrayzorFolder` 等键继续保留。
- **不再包含 PowerShell 脚本与 WPF 字体资源**：程序为标准原生 Windows x64 可执行文件，内置图标与默认提示音；完整版额外集成 scrcpy 与 Syncthing。
- **安装目录**：默认 `%LOCALAPPDATA%\MD3Notify`；Rust 版使用独立 AppId，首次从 1.x 升级建议先卸载旧版。
- **仅完整版集成第三方工具**：精简版需要本机已有 scrcpy / Syncthing，或安装后在设置中指定路径；未安装时通知、剪贴板、历史、发送到手机、定时关机等功能不受影响。
- **渲染后端与软件渲染**：默认发行版仅编入 Slint `femtovg`（OpenGL），以减小体积并获得硬件加速流畅度；若需省 GPU 驱动常驻内存，可用 Cargo feature 构建软件渲染版本：`cargo build --release --locked --no-default-features --features renderer-software`（软件渲染与 RDP 会话下自动关闭 `drop-shadow`）。

## 系统要求

- Windows 10 1809 及以上 / Windows 11（x64）
- 发送到手机需安装 KDE Connect（`kdeconnect-cli`）
- 完整版无需额外配置 scrcpy / Syncthing；精简版可按需自备

## 校验

下载后可使用 `SHA256SUMS.txt` 校验两个安装包的 SHA-256：

```powershell
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Full-Setup-v__VERSION__.exe
Get-FileHash -Algorithm SHA256 .\MD3Notify-Rust-Slim-Setup-v__VERSION__.exe
```

完整使用说明、配置字段表与常见问题请阅读仓库 [README.md](https://github.com/fantasy467/md3-notify-windows/blob/v__VERSION__/README.md)（随安装包附带）及 [README.rust.md](https://github.com/fantasy467/md3-notify-windows/blob/v__VERSION__/README.rust.md) 开发记录。
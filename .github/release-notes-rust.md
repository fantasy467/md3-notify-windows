# MD3 Notify __VERSION__ — 纯原生 Rust 重写

这是 MD3 Notify 发布以来最大的一次升级：整个应用从 **PowerShell 5.1 + WPF** 彻底重写为 **纯原生 Rust + Slint 1.19.1 + windows-rs**。2.0 不是旧脚本的补丁版本，而是一次架构级重生——不依赖 PowerShell、WPF、WebView2、Tauri、Electron 或 Qt，启动更快、常驻更轻、界面与交互全面对齐 Material Design 3 Expressive（MD3E）。

## 为什么这次重写意义重大

- **彻底摆脱 PowerShell / WPF 运行时**：不再需要启动 PowerShell、加载 WPF 程序集或解析庞大的 `.ps1` 脚本；安装包里只有一个原生 `md3-notify.exe`（约14MB）和图标/提示音等资源。
- **纯原生 Rust 架构**：单一 bin 可执行文件，核心功能拆分为独立模块：`clipboard_watch`（剪贴板事件）、`notif_watch`（WinRT 通知）、`folder_watch`（目录监控）、`scrcpy`（多设备投屏）、`send_to_phone`（KDE Connect 发送）、`syncthing` / `sunshine`（外部工具托管）、`shutdown`（定时关机）、`system_font`（系统字体）、`theme`（主题与 Win32 窗口增强）。
- **原生 Win32 / WinRT / COM / DirectWrite**：窗口置顶与无焦点浮层、任务栏隐藏、DWM 原生圆角、WinRT 通知监听、剪贴板监听、目录监控、全局热键、DirectWrite 字体解析全部直接调用 Windows API；后台进程统一 `CREATE_NO_WINDOW`，不再闪黑框。
- **低内存与按需加载**：设置、通知历史、剪贴板编辑、关机胶囊全部按需创建、关闭销毁，**没有任何启动预热窗口**；设置/历史/编辑关闭及卡片清空后调用 `SetProcessWorkingSetSize(-1, -1)` 释放冷工作集；常驻内存目标10–35MB。
- **原生 MD3E 界面与动效**：颜色、圆角、间距、字阶、StateLayer、阴影与 Motion 曲线集中在 `ui/theme/tokens.slint`；Slint 原生 `animate` 完成通知弹出/退出/让位、Tabs 指示条滑动、Switch、Copy 勾选等动画，不再逐帧移动多个顶层窗口。
- **完整源码可维护**：Slint 组件集中在 `ui/components/`，主题 Token 集中在 `ui/theme/`，业务逻辑在 `src/`；CI 使用 `windows-latest` 保持0编译警告。

## 安装包（完整版 / 精简版）

| 版本 | 文件 | 内置第三方工具 |
| --- | --- | --- |
| 完整版 Full | `MD3Notify-Rust-Full-Setup-v__VERSION__.exe` | 最新官方 scrcpy __SCRCPY_VERSION__（win64 便携版）+ Syncthing __SYNCTHING_VERSION__（windows-amd64），开箱即用 |
| 精简版 Slim | `MD3Notify-Rust-Slim-Setup-v__VERSION__.exe` | 不集成第三方工具；自动查找本机已安装的 scrcpy / Syncthing，也可在设置中指定路径 |

- 默认安装到 `%LOCALAPPDATA%\MD3Notify`，无需管理员权限，简体中文 Inno Setup 向导。
- **完整版**把 scrcpy 放到 `{app}\scrcpy\`（含 `scrcpy.exe`、`scrcpy-server`、`adb.exe` 与全部 DLL），把 `syncthing.exe` 放到 `{app}\syncthing.exe`，并附带 `scrcpy\LICENSE.txt`、`licenses\Syncthing-LICENSE.txt` 等第三方许可。
- **精简版**不附带任何第三方二进制，适合已经安装 scrcpy / Syncthing，或只需要通知、剪贴板、历史与定时关机的用户。
- 两个版本共用同一 AppId 与安装目录，可直接覆盖升级或互相切换；从完整版换装精简版时会自动清理内置的 `scrcpy\` 与 `syncthing.exe`。
- 覆盖升级前自动结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`，避免文件占用；同目录已有 `md3_config.json`、`notify_history.json` 不会删除。
- 发布附带 `SHA256SUMS.txt`；CI 在发布前执行静默安装冒烟测试，验证完整版内容齐全、精简版覆盖完整版后清理干净。

## 从 1.x PowerShell 版升级

1. 先退出并卸载旧版 **MD3 Notify for Windows（1.x PowerShell 版）**，避免旧脚本托盘与 2.0 托盘同时常驻。
2. 安装 2.0 完整版或精简版；默认安装目录仍为 `%LOCALAPPDATA%\MD3Notify`。
3. 旧版 `md3_config.json` 与 `notify_history.json` 保持兼容，可直接继续使用；`_说明_*` 注释键与未知字段会保留。旧版 `.ps1`、`.vbs`、字体文件不再需要。
4. 旧版 1.x 的 AppId 与 2.0 不同；若两个版本同时存在，Windows「设置 → 应用」里会显示两个卸载项，建议卸载旧版。

## 2.0 核心功能一览

### 1) MD3E 原生界面与通知卡片

- 纯白无框悬浮卡片（Light `#FFFFFF` / Dark `#211F26`），无1px外框与分隔线，单层极轻阴影；卡片基准宽 `360px`，高度随标题和最多2行正文自动撑开。
- **单窗口通知栈**：全部活动卡片由同一个透明无边框顶层窗口承载，竖向等距排列（间距8px），由 Slint 原生动画完成弹出、退出与让位，不逐帧 `SetWindowPos`。
- **悬停交互**：悬停暂停倒计时、阴影平滑增强、右上角 `×` 渐显；同类状态卡片支持 `replace_key` 原地平滑过渡（如投屏显示/隐藏、发送中→成功/失败）。
- **点击动作**：文件夹卡片定位并选中文件，剪贴板卡片写回完整正文并抑制重复通知，通知卡片优先唤起来源应用或已有投屏窗口；`×` 仅关闭卡片。
- **绝不进任务栏 / Alt+Tab**：Toast 与关机胶囊绑定隐藏 owner 窗口，设置 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`，配合 `ITaskbarList::DeleteTab` 与 `SW_SHOWNOACTIVATE`，不抢输入焦点。
- **多屏与 DPI 防裁切**：显示前读取目标显示器 `rcWork` 工作区并按 DPI 钳制位置。
- 自动跟随 Windows 浅色/深色主题；内置 `pixel_warm_soft.wav`，其它通知/剪贴板提示音独立开关、可自定义 `.wav`、托盘一键静音。

### 1.5) MD3E 全局主题标准（默认云海蓝 + 13套配色）

- **默认主题改为云海蓝（Cloud Blue）**：废止旧版偏深紫，所有主题色整体比标准 MD3 浅一档，保持柔和通透；提供 `ThemeMode`（跟随系统 / 浅色 / 深色）与 `ThemePreset` 两个持久化配置字段。
- **13套内置主题预设**：云海蓝、雾薰紫、莓果粉、珊瑚桃、琥珀杏、鼠尾草绿、薄荷青、雾天蓝、靛青蓝、丁香粉紫、抹茶橄榄、暖沙褐、极简黑白（纯无彩色 chroma=0）；每套均包含 Light / Dark 的 primary、on-primary、primary-container、on-primary-container、页面背景、卡片色以及衍生中性文字与错误色。
- **白卡极性与悬浮层**：Light 有卡片页使用主题浅底背景，卡片/输入框/分组行统一纯白 `#FFFFFF`；Dark 有卡片页使用主题 Dark bg 与 Dark card，Toast / 下拉菜单 / 关机胶囊等悬浮层固定 `#2B2930`（极简黑白为 `#2A2A2D`）；零线框、零分隔线、静止卡片零阴影；悬浮层阴影 Light alpha 0.08 / Dark alpha 0.32。
- **设置页「外观与主题」**：上方「深浅模式」Connected ButtonGroup（跟随系统 / 浅色 / 深色）；下方「主题色」13枚圆形色块（单枚28px、gap 8px，7列等宽网格铺满右侧可用宽度，第二行6枚与首行严格对齐），显示当前深浅模式对应的 primary 色值；选中态外扩2px显示2px primary 圆环 + 内部14px 对勾；鼠标悬停显示中文名称 Tooltip。
- **点击立即全局热生效并持久化**：切换深浅模式或主题色立即更新所有已打开窗口、Toast 与关机胶囊，并写入 `md3_config.json`，无需重启。
- **托盘隐藏态图标改为红色**：投屏收起/隐藏时托盘图标由绿色改为红色 `app_icon_hidden.ico`，保持原有蓝色铃铛形状与全尺寸 ICO 质量，更容易区分「正在投屏但已隐藏」状态。

### 2) 通知来源与历史

- **剪贴板监听**：隐藏消息窗口 + `AddClipboardFormatListener` 事件驱动，忽略空文本与连续重复内容。
- **WinRT 系统通知**：`UserNotificationListener` 后台线程监听，按 `WatchedApps` 同时匹配 `DisplayName` 与 `AppUserModelId`（内置 KDE Connect / Telegram / AyuGram / SyncTrayzor）；权限或异常会提示并记录日志。
- **文件夹监控**：`ReadDirectoryChangesW` 监控新增文件，过滤 `.tmp` / `.crdownload` / `.part` / `.syncthing.*` / `~$*`，识别 PixPin 等临时随机后缀（如 `foo.png.RSqJxM`）并延迟250ms确认，避免一张截图弹两条通知。
- **通知历史窗口**：按需创建、关闭销毁；顶部整块可点击搜索框（`Esc`/空白失焦）；严格3列列表（图标 / 弹性文本 / 右对齐 Copy 按钮）；点击复制正文、文件夹定位文件；记住窗口位置大小并钳制在工作区；默认历史上限50条。
- **剪贴板编辑窗**：启动后预创建隐藏实例实现秒开并强制前台聚焦；多行编辑、`Ctrl+Enter` 保存并复制、`Esc` 取消、**保存为 TXT**、记住窗口大小。
- 托盘「通知」子菜单：查看通知记录、清空通知历史（位于查看记录正下方）、暂停剪贴板通知、暂停其它通知、静音提示音、测试其它通知、测试发送文件动画；开关实时生效并写入配置。

### 3) scrcpy 多设备投屏

- **真正的多实例并存**：按 serial 维护独立 `scrcpy.exe` 实例，新设备不再踢掉正在投屏的另一台；点击已运行设备则恢复/置顶；退出主程序统一清理全部托管子进程。
- **托盘「投屏指定设备」**：后台异步执行 `adb devices -l`，列出 USB/无线设备与主力机标记；无设备显示禁用占位项。
- **连接时自动投屏**、**左键托盘 / 全局热键（默认 `Alt+.`）秒显秒隐**不断连、隐藏态切换红色图标 `app_icon_hidden.ico`。
- **按设备记住投屏窗口位置**（`ScrcpyWindowPositions`），下次启动自动带上 `--window-x/--window-y`。
- **稳健冷启动**：`-s <serial>` 独立参数、`ScrcpyArgs` 正确拆分、`current_dir` 为 scrcpy 目录；捕获 `stderr`，启动3秒内非0退出立即弹错误卡片显示关键报错行。
- 设置页支持渲染驱动（`--render-driver`）下拉、`--video-bit-rate`（单位提示如 `15M`）、编码器、音频、最大尺寸/帧率、键鼠与窗口参数等；纯空格窗口标题也可生效。
- 完整版内置最新官方 scrcpy；精简版自动查找本机 scrcpy。

### 4) 零黑框「发送到手机」

- 原生 Rust 调用 `kdeconnect-cli`（UTF-8 + `CREATE_NO_WINDOW`），彻底替代会闪黑框的 `.bat`。
- 资源管理器右键 **发送到 → 发送到手机** 调用 `md3-notify.exe --send <file>`。
- 发送瞬间立即弹出常驻 MD3E 形变加载卡片（文件名+大小），后台线程执行发送；完成后同一卡片原地过渡为绿色成功卡片或红色错误卡片，不伪造进度百分比。
- 设置页「KDE Connect」设备下拉切换到该页时才异步懒加载，兼容 Store 版 `WindowsApps` 路径。

### 5) 外部工具：Syncthing 独立设置页 / Sunshine

- 托盘新增统一 `外部工具` 子菜单，集中管理 Syncthing 与 Sunshine。
- **Syncthing 独立设置页（设置窗口第 6 个标签页）**：直连本地 Syncthing REST API（后台线程异步请求，不阻塞 UI），自动读取 `config.xml` 中的 API Key 与监听地址，也支持手动填写 API Key 覆盖；展示运行状态并提供启动 / 停止 / 重启 / 刷新 / 打开 Web 管理页备用入口，展示本机 Device ID 并一键复制；新增配置字段 `SyncthingHomeDir`（`--home`）、`SyncthingApiKey`（可选覆盖），与既有 `SyncthingExePath` / `SyncthingWebUrl` / `AutoStartSyncthing` 一并集中在本页。
- **同步文件夹管理**：列表展示名称、Folder ID、本地路径、同步类型、实时状态（空闲 / 同步中 / 已暂停 / 异常）与已共享设备；支持立即重扫、暂停 / 恢复、编辑、移除（二次确认，仅从 Syncthing 配置移出，绝不删除磁盘文件）；添加 / 编辑表单支持目录浏览、自动生成 Folder ID、同步类型与共享设备勾选；默认勾选并套用「极速双向同步」预设（`type=sendreceive`、`fsWatcherEnabled=true`、`fsWatcherDelayS=1`、`ignoreDelete=false`、`versioning.type=""`），编辑已有文件夹时提供「一键应用极速双向同步」。
- **设备与待处理请求**：已配对设备实时在线 / 离线，支持新增 / 移除；待确认的新设备配对请求与待接收的文件夹共享请求直接显示在页内，支持一键接受（接受文件夹时选择本地路径并默认套用极速预设）或忽略。
- **Syncthing 托管**：静默启动/关闭本地现有 `syncthing.exe`（`--no-browser --no-console` + `CREATE_NO_WINDOW`），支持 `--home` 数据/配置目录，沿用原有配置目录与设备配对；Web 未就绪时先尝试拉起并等待端口，失败弹出明确错误卡片；退出时优先 REST API 优雅关闭；自动查找程序目录、PATH、SyncTrayzor 常见目录；完整版已内置 Syncthing。
- **Sunshine**：探测 `SunshineService` 状态（运行中/已停止/已暂停/切换中/未安装/未知），支持打开 Web 控制台与启动/停止/重启服务；仅点击服务控制时通过 `ShellExecuteW("runas")` 提权，主程序不常驻管理员权限。

### 6) 定时关机与倒计时悬浮胶囊

- 托盘「定时关机」子菜单：1 / 5 / 15 / 30分钟、1 / 2小时、立即关机（带确认框）、取消关机。
- 可拖动无边框悬浮胶囊实时显示倒计时并带取消按钮；托盘菜单标题同步剩余时间；最后60秒弹出提醒卡片；退出/重启/取消时清理干净，不遗留系统关机计划。

### 6.5) 通知卡片两阶段动画与细节修复（v2.2.1）

- **单窗口 VecModel + 绝对定位动画**：ToastStackWindow 不再用固定槽位属性/VerticalLayout 排版卡片；新卡片推入模型时 `mounted=false`（`y = target_y + 28px`、`opacity=0`），下一 tick 后置 `mounted=true` 由 Slint 原生 `animate` 播纯垂直上滑（320ms 弹簧曲线）+ 淡入（220ms）；连续通知时旧卡通过更新 `target_y` 实时平滑上推、可打断；退场上浮 12px 淡出 220ms 后延迟 240ms 移除并平滑补位。
- **文件夹监控通知提示音**：修复此前漏播提示音、停留时长误用剪贴板时长的问题；现使用其它通知停留时长与提示音配置（受全局静音与暂停其它通知控制），历史来源显示「文件」。
- **投屏时保持亮屏**：新增 `--keep-active`「保持活跃」开关（与「熄灭手机屏幕」组合：手机黑屏但模拟用户活动保持活跃、不锁屏，投屏画面持续亮屏不熄灭）；新增 `--screen-off-timeout=秒` 解析、保存与设置页输入项；「保持不锁屏」`--stay-awake` 明确标注仅插电时有效。

### 7) 6标签页 MD3 设置窗口

- 按需创建、关闭销毁；支持拖动边缘缩放并记住大小；底部「取消 / 应用（生效不关窗）/ 保存（生效并关闭）」。
- `投屏` / `画质与控制` / `通知卡片` / `应用与跳转` / `KDE Connect` 5个标签页覆盖全部配置；监控目录多行输入框自动增高并支持原生文件夹选择框；ADB 设备自动刷新；开机自启与托盘双向同步。

### 8) 跟随系统界面字体（兼容 noMeiryoUI）

- 默认关闭，开启后重启生效；读取完整 `LOGFONTW`，首选 DirectWrite 官方 `IDWriteGdiInterop::CreateFontFromLOGFONT` 解析族名与 `GetWeight()`，失败时才遍历系统字体比对 `FULL_NAME` / `WIN32_FAMILY_NAMES + WIN32_SUBFAMILY_NAMES` / 去后缀家族名。
- 同时注入 `resolved_family` 与 `resolved_weight`：优先 `en-US` 族名，字重>400时普通界面文本按 `max(原MD3E字重, 系统字重)` 抬升；图标矢量 Path 不受影响。
- 每次启动在 `md3_config.json` 同级写入 `system_font.log`，含 `raw_logfont_face`、`raw_lf_weight`、`matched_en_us`、`matched_localized`、`resolved_family`、`resolved_weight`、`resolve_method`、`fallback_used`、`reason`、`font_source`，便于核对字体是否真正命中。

## 相比 1.x 的行为与兼容说明

- **配置与历史文件兼容**：字段缺失自动使用默认值；`HistoryMaxItems` 默认50（可在设置调整）；旧配置里 `SyncTrayzorFolder` 等键继续保留。
- **不再包含 PowerShell 脚本与 WPF 字体资源**：程序为标准原生 Windows x64 可执行文件，内置图标与默认提示音；完整版额外内嵌 scrcpy 与 Syncthing。
- **安装目录不变**：仍为 `%LOCALAPPDATA%\MD3Notify`，但 2.0 使用独立 AppId，升级前建议先卸载旧版。
- **仅完整版集成第三方工具**：精简版需要本机已有 scrcpy / Syncthing，或安装后自行在设置中指定路径；未安装时通知、剪贴板、历史、发送到手机、定时关机等功能不受影响。
- **软件渲染备用**：Slint 默认编入 femtovg 与 software 两种后端，设置环境变量 `SLINT_BACKEND=software` 可切换到软件渲染以节省 GPU 驱动常驻内存（RDP 会话会自动关闭阴影）。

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

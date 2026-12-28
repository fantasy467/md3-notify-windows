# md3-notify-rust 开发与架构记录（v2.5.0）
> 最新状态（2026-12-28）：默认渲染后端已升级为 `winit + Skia`，进程启用 `PerMonitorV2` DPI 感知；设置页开关由 Rust 侧 CirrusMusic 闭式弹簧引擎驱动，加载态使用 m3shapes 官方 7 形状变形。下文历史记录中的 `femtovg` 体积/后端描述仅代表当时阶段。


轻量原生 Windows Material Design 3 通知工具：**纯原生 Rust + Slint 1.19.1 + windows-rs（无 WebView2，不使用 Tauri / Electron / Qt）**，单 bin 结构，目标常驻内存10–35MB。

自 v2.0.0 起，面向用户的完整说明见 [README.md](README.md) 与 [README.en.md](README.en.md)；本文件保留 Rust 重写线的开发阶段记录、修复细节与构建参数。

## v2.5.0（2026-12-26）：公开发布版（UI 与动效细节精修）

- **版本号**：2.4.0 → **2.5.0**；公开 Release 继续固定发布 Full（集成最新 scrcpy + Syncthing）与 Slim（不集成第三方工具）双安装包及 `SHA256SUMS.txt`，Tag 与 Cargo 版本一致。
- **关机倒计时胶囊**（`ui/shutdown_pill.slint`）：预警态图标由 `Theme.tertiary` 改为 `Theme.error`；倒计时文本显式指定 `font-family: "monospace"`，防止秒数变化导致文本宽度抖动。
- **下拉选择完整交互**（`ui/components/select.slint`）：箭头 `0° -> 180°` 旋转（200ms）；菜单 `Theme.menu-open-scale`（0.85 -> 1）缩放与淡入；选中项后先播放 100ms 淡出再 `close()`；超过 8 项用 `Flickable` 包裹滚动并在重新展开时回到顶部；触发器挂载 `MdFocusRing`（仅键盘焦点模式显示）。
- **标签栏**（`ui/components/tabs.slint`）：按压态 StateLayer 改回 `Theme.state-pressed`（0.10）；Tab 焦点环圆角改为 `0px`，不再套用 `card-radius`（17px）。
- **按钮与输入框细节**：`ui/components/button.slint` Elevated 的 `drop-shadow-offset-y` 与模糊同步 100ms 过渡；`ui/history.slint` 搜索框 `border-color` 增加 100ms 过渡；`ui/components/text_field.slint` 占位文字仅在 `text == ""` 时显示；`ui/settings.slint` Syncthing 本地保存路径「浏览...」按钮宽 64px -> 60px，与 scrcpy.exe / adb.exe 对齐。
- **过期注释清理**：`toast.slint`/`toast.rs`（8ms / 16px）、`switch.slint`（`surface-container-highest` 轨道）、`text_field.slint`（field-bg 实际色值 `#FFFFFF` / `#2B2930`）、`shutdown_pill.slint`（`floating-bg` 深色 `#2B2930`、预警 `error`）。

## v2.4.0（2026-12-26）：公开发布版（剪贴板编辑器滚动修复 + 字体适配规范 v2.0 收尾）

- **版本号**：2.3.0 → **2.4.0**；公开 Release 继续固定发布 Full（集成最新 scrcpy + Syncthing）与 Slim（不集成第三方工具）双安装包及 `SHA256SUMS.txt`，Tag 与 Cargo 版本一致。
- **剪贴板编辑器长文本滚动修复**（`ui/editor.slint`）：多行 `TextInput` 放入 `ScrollView`，`content-height: max(visible-height, text-input.preferred-height)`，滚动条可拖动、鼠标滚轮可滚至文末；底部「取消 / 保存为 TXT / 保存并复制」固定可见，不再被长文本挤出窗口；`cursor-position-changed` 光标跟随滚动，每次重新打开回到文本顶部。
- **字体适配规范 v2.0 全仓审计**：`ui/**/*.slint` 中 `font-family:` 硬编码 0 处（5 个顶层窗口统一 `default-font-family: Theme.font-family`）、`font-weight:` 硬编码 0 处；`ui/components/tabs.slint`、`ui/settings.slint` 共11处（22 个赋值）`type-weight` / `type-emph-weight` / `label-weight` 字面量 400/500 全部改为对应 `Theme.type-*-weight` token，统一受 `max(原字重, Theme.font-weight-floor)` 抬升。
- **非整百字重量化**（`src/system_font.rs`）：量化到最近标准百位阶梯（`550..=649 -> 600`、`650..=749 -> 700`，`100..=900` 钳制），规避 Slint 1.19.1 `femtovg/shared-parley + fontique` 在静态字重家族上对 `603` 这类权重的静默跳档；`raw_lf_weight` / `resolved_weight` 日志仍保留原始值。
- **渲染层观测日志**（`system_font.log`）：新增 `renderer="<当前 Slint 渲染后端名>"`（默认 `winit-femtovg`；软件渲染构建为 `winit-software`；环境变量 `SLINT_BACKEND` 优先）与 `text_antialias_mode="slint_default"`；不修改 Slint 渲染后端或抗锯齿链路。
- **同步修复**：包含上一版发布后的 `theme_presets.rs` 未使用字段警告消除，CI 保持 Rust 0 警告。
- **v2.4.0 发布后细节精修（2026-12-26）**：关机胶囊预警态改用 `Theme.error`（云海蓝等单色系主题也能明显区分）、倒计时数字显式指定 `monospace` 防宽度抖动；`select.slint` 增加箭头 0°→180° 旋转（200ms）、超过 8 项 `Flickable` 滚动、退出 100ms 淡出后再 `close()`、`Theme.menu-open-scale` 0.85 缩放与触发器 `MdFocusRing`；`tabs.slint` 按压态改回 `Theme.state-pressed`（0.10）、Tab 焦点环改为 0px 直角；Syncthing 本地保存路径「浏览...」按钮宽由 64px 统一为 60px；`button.slint` Elevated 阴影偏移与模糊同步 100ms 过渡、`history.slint` 搜索框边框 100ms 过渡、`text_field.slint` 占位符仅在文本为空时隐藏；清理 `toast.slint`/`toast.rs` 16ms/32px、`switch.slint` 轨道色、`text_field.slint` field-bg 色值与 `shutdown_pill.slint` 深色底色过期注释。

## v2.3.0（2026-12-26）：公开发布版（官方 M3E 图标 + 体积 / 内存 / 流畅度优化）

- **版本号**：2.2.2 → **2.3.0**；公开 Release 固定发布 Full（集成最新 scrcpy + Syncthing）与 Slim（不集成第三方工具）双安装包及 `SHA256SUMS.txt`。
- **图标**：软件内 17 个图标全部改为官方 Material Symbols Rounded（M3E）filled 字形路径，不打包整套字体/素材包；应用/任务栏/托盘三态图标由官方 `notifications` glyph 合成（蓝默认 / 黄投屏可见 / 红投屏隐藏），单个 ICO 约 23–24KB。
- **体积**：Slint 使用最小 features 并仅编入 femtovg + `lto = "fat"`，exe 由 16,254,464 字节降至 **14,308,864 字节**（约 -12.0%）；软件渲染保留为 Cargo feature `renderer-software`。
- **内存**：窗口 HICON 图标按 DPI 尺寸缓存复用；预建/关闭编辑窗口后回收冷工作集；`adb devices -l` 后台刷新由 2 秒改为 10 秒，减少临时进程创建。
- **流畅度**：Toast 窗口删除每帧多余目标属性写入并把显式阻尼 tick 提升至 8ms（适配高刷屏，空闲 0 CPU）；scrcpy 窗口检测改为 SDL 类名预过滤，避免每 250ms 对全部窗口调用 OpenProcess。
- **本版累计功能**：官方 M3E 图标与 13 套主题、Syncthing 独立设置页（REST 直连 / 文件夹 / 设备 / 待处理请求）、scrcpy 多设备并存与全量参数（含 CBR 固定码率、保持活跃、屏幕超时）、通知栈固定槽位平滑动画、历史/编辑窗口增强、KDE Connect 零黑框发送、定时关机胶囊等。
- **发布后修复（剪贴板编辑窗滚动）**：`ui/editor.slint` 将多行 `TextInput` 放入 `ScrollView`（`content-height = max(visible-height, preferred-height)`），光标移动时自动滚动跟随，长文本不再把底部按钮挤出窗口、可滚轮/拖动滚动条到末尾；每次重新打开回到文本顶部。
- **字体适配规范 v2.0 收尾补齐（2026-12-26）**：全仓 `ui/**/*.slint` 审计确认 `font-family:` 硬编码 0 处（5 个顶层窗口统一 `default-font-family: Theme.font-family` 继承）、`font-weight:` 硬编码 0 处；额外将 `ui/components/tabs.slint` 与 `ui/settings.slint` 中共 11 处 `type-weight` / `type-emph-weight` / `label-weight` 字面量（400/500）改为对应 `Theme.type-*-weight` token，全部跟随 `max(原字重, Theme.font-weight-floor)`。`src/system_font.rs::font_weight_floor` 注入前将非整百字重量化到最近标准百位阶梯（`550..=649 -> 600`，依此类推），规避 Slint 1.19.1 femtovg / shared-parley + fontique 对静态字重家族的静默跳档；`system_font.log` 保留原始 `raw_lf_weight` / `resolved_weight`，并新增 `renderer` 与 `text_antialias_mode`（当前 `slint_default`）。

## 体积 / 内存占用 / 流畅度优化（2026-12-26）

- **体积**：`Cargo.toml` 改为显式最小 Slint features（`std / backend-winit / compat-1-2 / raw-window-handle-06`，默认 `renderer-femtovg`），移除未使用的 `renderer-software`、`accessibility`、`system-tray` 编译产物；开启 `lto = "fat"`。软件渲染保留为可选 Cargo feature `renderer-software`（按需构建低 GPU 驱动内存版本）。
- **内存**：`src/theme.rs::apply_default_window_icon` 将 `LoadImageW` 返回的大/小 HICON 按 DPI 尺寸缓存复用，消除每次打开/复用设置、历史、编辑窗口重复加载造成的 USER/GDI 句柄与内存增长；预创建完成及编辑窗关闭隐藏后立即 `SetProcessWorkingSetSize(-1,-1)` 回收冷工作集（窗口实例仍保留以维持编辑窗秒开）。
- **流畅度**：
  - `ui/toast.slint` + `src/toast.rs`：删除每帧多余写入 Slint 的未使用 `target-y` / `target-opacity` 属性（每个槽位每帧少 2 次属性通知与重绘失效），只写 `current-y` / `current-opacity`；Toast 显式缓动 tick 从 16ms 提升为 **8ms**（依赖真实 `Instant` dt，最高适配 120Hz 显示器，由 Slint 按显示器刷新率节流；动画收敛即停，空闲仍 0 CPU）。
  - `src/scrcpy.rs`：窗口枚举改为**先按 SDL 窗口类名过滤**，仅对候选窗口调用 `OpenProcess / QueryFullProcessImageNameW`；`has_visible_scrcpy_window` 先判 `IsWindowVisible` 并找到即停。消除后台每 250ms 对系统全部标题窗口反复 OpenProcess 的隐性 CPU 抖动（空闲扫描开销大幅下降）。
  - `src/main.rs`：托盘「投屏指定设备」的 `adb devices -l` 后台刷新间隔从 2 秒放宽到 **10 秒**，大幅减少常驻期间反复创建 adb.exe 进程的 CPU/内存毛刺；通知/投屏/Tray 状态响应不受影响。
- **可读性**：`src/toast.rs` 的 `set_slot_anim_in_win` 精简为只接收 `(slot, current_y, current_opacity)`。

## 图标统一改用官方 M3E（Material Symbols Rounded）素材集（2026-12-26）

- **软件内全部图标改用官方 Material Symbols Rounded（M3E 素材库）filled 字形路径**（`ui/components/icon.slint`）：不再使用手写描边路径，覆盖 `content_copy / close / content_paste / notifications / folder / timer / error / check / keyboard_arrow_down / search / web_asset / description / cast / tune / link / send / smartphone` 共 17 个实际使用的图标；只内嵌这 17 条 SVG 官方路径（总计约 5.7KB 字符），**不打包整套图标字体或素材包**，保持 exe 体积精简。
- **应用/任务栏/托盘三态图标改用官方 `notifications` filled 字形合成**（`assets/app_icon.ico`、`assets/app_icon_hidden.ico`、`assets/app_icon_active.ico`）：由官方铃铛矢量路径生成全部 7 档 PNG 帧（16/24/32/48/64/128/256），替代此前手工绘制铃铛轮廓，16px 任务栏/高 DPI 托盘下边缘更锐利；保留蓝色（默认）/ 黄色（投屏中可见）/ 红色（投屏中隐藏）三态配色，ICO 体积同时由约 31KB 降至约 23–24KB。
- **构建嵌入与交付不变**（`build.rs`）：仍由 `build.rs` 将 `assets/app_icon.ico` 嵌入 exe 图标资源（资源 ID 1），`windows-latest` CI 与 `md3-notify-rust-windows-x64` Artifact 名称保持不变。

## v2.2.2（2026-12-26）：补全 scrcpy `--keep-active`「保持活跃」

- **新增 `--keep-active` 参数解析/重建与设置页「保持活跃」开关**（`src/scrcpy.rs`、`src/settings.rs`、`ui/settings.slint`）：对应 scrcpy 5.2「Keep the screen on by simulating user activity」；与「熄灭手机屏幕」`--turn-screen-off` 组合时，手机屏幕熄灭但系统持续模拟用户活动保持活跃，不锁屏，电脑投屏画面保持亮屏不熄灭。
- 默认 `ScrcpyArgs` 加入 `--keep-active`（已有配置可在设置页「常用参数」手动开启「保持活跃」后应用）；「保持不锁屏」`--stay-awake` 仍标注仅插电时有效。

## v2.2.1（2026-12-26）：通知卡片两阶段动画重构 + 文件夹通知提示音 + 熄屏超时设置

- **通知卡片动画重构**（`ui/toast.slint`、`src/toast.rs`）：改为单窗口 `VecModel` + 绝对定位（显式 `x` / `y`，不放入 `VerticalLayout` / `ListView`），Rust 侧稳定递增 `id` 与 `target_y` 计算；新卡片两阶段 `mounted` 入场（首帧 `y = target_y + 28px`、`opacity = 0`，约 32ms 后置 `mounted = true` 触发 `y` 320ms `cubic-bezier(0.27, 1.06, 0.18, 1.0)` + `opacity` 220ms 淡入）；连续添加时旧卡 `target_y` 实时平滑上推可打断；`exiting` 退场 `y -12px` + `opacity -> 0`（220ms）后 240ms 移除并让其余卡片下落补位；无逐帧 `SetWindowPos`。
- **文件夹监控通知**（`src/main.rs`）：修复漏接提示音与停留时长误用问题；现受「其它通知播放提示音」`NotifSoundEnabled` / `NotifSoundFile` / 全局静音控制，停留时长改用 `NotifDisplayMs`，历史记录来源补为「文件」。
- **scrcpy 投屏时保持亮屏**（`src/scrcpy.rs`、`src/settings.rs`、`ui/settings.slint`）：新增 `--screen-off-timeout=秒` 解析、配置与设置页「投屏时保持亮屏」输入（留空跟随手机原超时）；「保持不锁屏」标注仅插电有效。

## v2.2.0（2026-12-26）：独立 Syncthing 设置页（REST API 直连）

- **新增 `src/syncthing_api.rs`**：纯 `std::net::TcpStream` HTTP/1.1 客户端（支持 Content-Length / chunked），自动从 `<SyncthingHomeDir>/config.xml` 或默认 `%LOCALAPPDATA%\Syncthing\config.xml` 读取 `<apikey>` 与 `<gui><address>` 监听地址；支持 `SyncthingApiKey` 手动覆盖（不写日志）；所有请求均在后台线程执行，禁止阻塞 UI。
- **新增设置窗口第 6 个标签页 `Syncthing`**（`ui/settings.slint`）：服务状态（运行中 / 未启动 / 连接失败）与启动 / 停止 / 重启 / 刷新 / 打开 Web 管理页；本机 Device ID 一键复制；`AutoStartSyncthing`、`SyncthingExePath`、`SyncthingHomeDir`（`--home`）、`SyncthingWebUrl`、`SyncthingApiKey`；原「应用与跳转」中的重复 Syncthing 分组已移除。
- **同步文件夹管理**：`/rest/config/folders`、`/rest/db/status`、`/rest/db/scan`；列表展示名称 / Folder ID / 路径 / 同步类型 / 实时状态（空闲 / 同步中 / 已暂停 / 异常）/ 已共享设备；支持立即重扫、暂停 / 恢复、编辑、移除（二次确认，仅移出配置不删磁盘文件）；添加 / 编辑表单支持原生目录选择、自动生成 Folder ID、类型选择、共享设备开关；默认勾选「极速双向同步」预设（`type=sendreceive`、`fsWatcherEnabled=true`、`fsWatcherDelayS=1`、`ignoreDelete=false`、`versioning.type=""`），编辑时提供「一键应用极速双向同步」。
- **设备与待处理请求**：`/rest/config/devices`、`/rest/system/connections`、`/rest/cluster/pending/*`；已配对设备在线 / 离线状态与新增 / 移除；待确认设备配对请求和待接收文件夹共享请求页内展示，支持一键接受（文件夹选定本地路径并默认套用极速预设）或忽略。
- **新增配置字段**（`src/config.rs`，`#[serde(default)]` 兼容旧配置并保留 `_说明_*`）：`SyncthingHomeDir`、`SyncthingApiKey`。
- **Syncthing 托管增强**（`src/syncthing.rs`）：`set_options` 同步 exe / `--home` / Web / API Key；启动时若配置了数据目录则传 `--home=<dir>`，否则自动识别；`reap_or_kill_owned` 配合后台 REST 优雅关闭；绝不删除或清空用户数据目录。

## v2.1.1（2026-12-26）：托盘「清空通知历史」移入「通知 ▸」

- 将「清空通知历史」从「系统 ▸」二级菜单移到「通知 ▸」二级菜单，位于「查看通知记录」正下方，符合通知相关操作统一收纳；菜单项回调与 ID 保持不变。
- 设置页「主题色」13枚色块改为7列等宽网格铺满右侧可用宽度，消除右侧大片留白；第二行6枚与首行严格垂直对齐，选中圆环/对勾随列居中。

## v2.1.0（2026-12-26）：MD3E 全局主题标准 13 套预设 + 隐身托盘图标改红色

- **默认主题改为云海蓝（Cloud Blue）+ 13套浅一档内置主题色**（`src/theme_presets.rs`、`src/theme.rs`、`ui/theme/tokens.slint`）：支持云海蓝、雾薰紫、莓果粉、珊瑚桃、琥珀杏、鼠尾草绿、薄荷青、雾天蓝、靛青蓝、丁香粉紫、抹茶橄榄、暖沙褐、极简黑白；新增配置字段 `ThemeMode`（system/light/dark）与 `ThemePreset`（默认 cloud_blue）。
- **主题 Token 注入**：`ThemeSnapshot` 携带完整解析后的 `ThemePalette`（primary/容器/页面背景/卡片/纯白输入框/中性文字/错误色/轮廓色）；深色悬浮层统一 `#2B2930`（极简黑白 `#2A2A2D`），Toast / 下拉菜单 / 关机胶囊使用 `Theme.floating-bg`；悬浮层阴影统一 Light alpha 0.08 / Dark alpha 0.32；Light 输入框纯白 `#FFFFFF`。
- **设置页「外观与主题」**（`ui/settings.slint`）：深浅模式 Connected ButtonGroup（跟随系统/浅色/深色）+ 13枚圆形主题色块（28px、gap 8px，7列等宽铺满右侧宽度、第二行6枚+占位列与首行对齐，选中态外扩2px primary 圆环 + 14px 对勾，悬停显示中文 Tooltip）；点击立即调用 `theme::set_preferences` 持久化并全局热更新全部窗口/Toast/胶囊。
- **主循环热更新**：`theme::take_dirty()` 让设置页修改在下一 250ms tick 立即同步；系统跟随模式仍每2秒检测 Windows 主题变化。
- **托盘隐藏态图标改红色**：`assets/app_icon_hidden.ico` 与根目录 `app_icon_hidden.ico` 由绿色重着色为红色，保留原蓝色图标铃铛形状与7种尺寸（16/24/32/48/64/128/256）。

## v2.0.0（2026-12-26）：公开发布版

- 版本号由 v0.5.5 直接提升至 **2.0.0**，作为彻底 Rust 重写后的首个公开大版本发布；安装包继续分为完整版 Full（集成最新 scrcpy / Syncthing）与精简版 Slim。
- 面向用户的 `README.md` / `README.en.md` 彻底重写为 Rust 2.0 说明；删除旧界面截图目录与全部图片引用；安装包改为附带新版 `README.md`。
- `.github/release-notes-rust.md` 重写为详细的 Rust 重写版发布说明，发布工作流按 `v2.0.0` 标签自动构建并发布公开 Release。

## v0.5.5（2026-12-26）：GDI Interop 解析 noMeiryoUI 全名 + 系统字重抬升

- **修复 `"鸿蒙黑体 SemiBold"` 等 GDI 全名/含字重后缀字体匹配失败**（`src/system_font.rs`）：首选 `IDWriteGdiInterop::CreateFontFromLOGFONT(&ncm.lfMessageFont)` 解析完整 `LOGFONTW`（同时保留注册表回退），从返回 `IDWriteFont` 读取 `GetFontFamily().GetFamilyNames()` 与 `GetWeight()`；仅当 `CreateFontFromLOGFONT` 失败时才遍历系统字体集合，先比对 `DWRITE_INFORMATIONAL_STRING_FULL_NAME` / `WIN32_FAMILY_NAMES + WIN32_SUBFAMILY_NAMES`（`resolve_method="info_string"`），再退回去掉样式后缀的家族名扫描（`resolve_method="family_scan"`）。
- **字重注入**：`Theme.font-weight-floor`（默认 `400`）由 `system_font::font_weight_floor()` 注入；仅系统字体解析成功且 `resolved_weight > 400` 时设为该字重，`ui/theme/tokens.slint` 全部普通文本字重 token 统一 `max(原 MD3E 字重, font-weight-floor)`，图标 Path 与等宽文本不受影响；开关关闭或解析失败时保持原字体与字重。
- **诊断日志扩展**：在原有字段基础上新增 `raw_lf_weight=<u32>`、`resolved_weight=<u32>`、`resolve_method="<gdi_interop|info_string|family_scan|none>"`，仍覆盖写入 `md3_config.json` 同级 `system_font.log`。

## v0.5.4（2026-12-26）：监控目录多行框自适应 + 系统字体诊断日志

- **监控目录多行输入框自动增高**（`ui/components/text_area.slint` + `ui/settings.slint`）：`MdTextArea` 高度改为 `Math.max(area-height, input.preferred-height + 20px)` 并开启 `clip`，设置行随内容撑高；3 行及以上路径完整显示，继续增加时由设置页 `ScrollView` 滚动，「浏览添加...」可持续追加目录。
- **系统字体解析与诊断日志增强**（`src/system_font.rs` + `src/main.rs`）：DirectWrite 命中后同时提取 typographic Family Name 的 `en-US` 英文名与本地化名并优先返回 `en-US`；`system_font.log` 改为覆盖写入 `md3_config.json` 同级目录并带时间戳，字段补齐 `config_follow_system_font`、`config_json_value`、`matched_en_us`、`matched_localized`、`font_source`。

## 系统界面字体开关 + 设置页 640×560 紧凑重排（2026-12-26 / v0.5.3）

### 清理旧字体补丁 + 单一隔离解析模块
- **已移除的旧 noMeiryoUI 补丁**：`src/theme.rs` 中的 `MessageFont` 注册表解析/`parse_message_font*`/`read_message_font_bytes`、字重偏移 `Theme.font-weight-offset` 及所有组件级 `font-weight`/`font-family` 覆盖、`Cargo.toml` 的 `unstable-fontique-012` 与字体文件动态注册代码、主循环每秒字体热查询；此前分散在 `ui/components/typography.slint`、`text_field.slint`、`text_area.slint`、`editor.slint`、`history.slint` 的字体覆盖全部移除。
- **新增持久化开关**：`FollowSystemFont`（默认 `false`），位于设置页「应用与跳转」→「界面与字体」；标题「跟随系统界面字体（兼容 noMeiryoUI）」，说明「开启后读取 Windows 系统消息字体，重启应用生效；图标字体与等宽字体不受影响。」切换后立即写入 `md3_config.json`，重启应用生效（非 Windows 隐藏该选项）。
- **单一隔离模块 `src/system_font.rs`**：仅当 `FollowSystemFont == true` 时在启动阶段执行一次并缓存：首选 `SystemParametersInfoW(SPI_GETNONCLIENTMETRICS).lfMessageFont.lfFaceName`（仅 API 失败才回退 `HKCU\Control Panel\Desktop\WindowMetrics\MessageFont`）；用 DirectWrite `IDWriteFactory::GetSystemFontCollection` 遍历系统字体并同时比对所有本地化名称表（`zh-CN` / `zh-TW` / `en-US` / 当前系统 locale），命中后同时提取 typographic Family Name 的 `en-US` 英文名与本地化名，**优先把 `en-US` 英文名注入 Slint**（仅无 `en-US` 条目时退回本地化名）；GDI 面名样式后缀（如 `Semibold`）只用于比对，不会当作族名返回。失败/为空/未匹配时静默回退应用默认字体。
- **`Window.default-font-family: Theme.font-family`**：全部 5 个顶层 Slint 窗口（`ToastStackWindow` / `SettingsWindow` / `HistoryWindow` / `EditorWindow` / `ShutdownPillWindow`）统一在根级绑定，组件不再单独覆盖字体。`system_font::initialize` 在启动最早阶段、任何窗口创建/展示之前执行，结果缓存后由 `theme::snapshot()` 注入；运行时无热轮询、无逐帧系统查询。Slint 默认仅编入 `femtovg`（OpenGL，按需切换软件渲染见下文「体积/内存/流畅度优化」与「Slint 渲染后端说明」），通过系统字体集合按 family name 解析，不依赖 `unstable-fontique-012`。
- **启动诊断日志（每次启动覆盖写入一行，带时间戳）**：写入 `md3_config.json` 同级目录的 `system_font.log`（避免 Windows GUI 子系统吞掉 stdout），同时打印到 stdout：`[SystemFont] time="<ISO8601>" enabled=<true|false> config_follow_system_font=<true|false> config_json_value="<FollowSystemFont=...>" raw_logfont_face="<原始值>" matched_en_us="<en-US 族名>" matched_localized="<本地化族名>" resolved_family="<最终注入值>" fallback_used=<true|false> reason="<ok|disabled|api_failed|not_found|non_windows>" font_source="<spi|registry|none>"`。

### 设置窗口桌面紧凑重排（`ui/settings.slint`）
- 默认窗口 640×560（min 580×480）；Tabs 高 40、icon 16、文字 13px/500、指示条 2.5px；内容区 padding 8/14/10/14，组间 10，组标题 11.5px/500 高 18 下距 4；底栏高 48、无顶线，提示「应用：生效不关窗 · 保存：生效并关闭」，按钮统一高 30 / radius 15 / padding-x 14 / gap 6。
- 桌面控件：Switch 轨道 42×24（radius 12；knob 14/18/20，x 5/21、2/19）；TextField/Select 高 32 / radius 8 / padding-x 10 / 字号 12.5；辅助按钮高 32 / radius 8 / 12px 500；分组外角 12 / 内角 4。
- 「投屏」页 2 列紧凑网格重排，640×560 下零滚动一屏全显：自动投屏/多设备双列开关；「主力机序列号」左 112 + 右 2 行（≤76px，序列号完整显示 + 设备 Select + 刷新 + 「N台」32px 微标不截断）；scrcpy.exe/adb.exe 两行左 112 / 中弹性输入 / 右 60px 等宽按钮；常用参数 2 列 3 行（含 76×30 行内高度输入框）。
- 其余 4 个标签页统一纯开关 2 列网格、输入/路径行左 112 + 操作按钮 60、去冗余副文案；新增 `AdbDeviceCount` 供微标显示实时设备数。

## 菜单宽度收口（2026-12-26 / v0.5.1）

- 托盘 `外部工具 ▸ Sunshine ▸` 去掉超长项文案：状态改为 `状态：运行中/已停止/…`，控制台改为 `打开 Web 控制台`（点击仍打开 `https://localhost:47990`），服务操作精简为 `启动服务 / 停止服务 / 重启服务`，避免 Windows 按最长子菜单项把根菜单撑宽。

## 本轮修复（2026-12-25 批测三 / v0.5.0）

- **Toast 上移动画取消闪烁（`ui/toast.slint`、`src/toast.rs`）**：5 个固定槽位改为独立具名组件 + 逐属性写入（不再更新 VecModel 行触发组件重建），上移让位使用 320ms 标准减速 `cubic-bezier(0.2,0,0,1)` 原生动画；窗口仍为固定预留高度单窗口，不逐帧 `SetWindowPos`。
- **两态通知卡片过渡（`src/toast.rs`、`ui/toast.slint`）**：同 `replace_key` 卡片切换（投屏显示/隐藏、发送中→成功/失败）先 110ms 内容淡出，替换文本/图标/色调后 140ms 淡入，不再瞬切。
- **MD3 Expressive 加载动画（`ui/components/loading_indicator.slint`）**：发送中通知卡片与 KDE 设备加载统一改用 12 条环形加载器（原生连续旋转 + 呼吸缩放），移除横向不确定进度条，避免低帧率/卡顿。
- **设置页 ADB 设备自动加载（`src/main.rs`）**：打开或复用设置窗口时自动后台刷新 `adb devices -l` 填充设备下拉，无需手动点「从 ADB 刷新/选择」。
- **纯空格自定义窗口标题（`src/settings.rs`、`src/scrcpy.rs`）**：保留全部空格不再 trim，`--window-title="   "` 作为独立参数传入 scrcpy 并生效。
- **开机自启默认开启且状态统一（`src/config.rs`、`src/main.rs`）**：新增 `AutoStart`（默认 `true`），启动时同步 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`；设置页开关与托盘「系统 ▸ 开机自启」双向实时同步并写回配置。
- **托盘通知菜单收拢（`src/tray.rs`、`src/main.rs`）**：原「通知开关 ▸」改名「通知 ▸」，统一收纳「查看通知记录 / 暂停剪贴板通知 / 暂停其它通知 / 静音提示音 / 测试其它通知 / 测试发送文件动画」；托盘与设置页共用同一套测试通知与发送动画函数。
- **剪贴板编辑窗口（`ui/editor.slint`、`src/main.rs`）**：启动后第 1 个 poll tick 预创建隐藏实例（屏幕外 show→hide），关闭只隐藏复用，秒开；每次打开主动聚焦文本输入框并增强前台激活；记住窗口大小 `EditorWindowW/H`；新增「保存为 TXT」按钮与原生 `IFileSaveDialog` 保存。
- **记忆各设备投屏窗口位置（`src/scrcpy.rs`、`src/config.rs`、`src/main.rs`）**：按 serial 持续采集 `GetWindowRect` 位置写入 `ScrcpyWindowPositions`，下次启动该设备自动追加 `--window-x/--window-y`（超出虚拟屏幕则回退默认居中）；退出/重启前再次采集。

新增配置字段：`AutoStart`（默认 `true`）、`ScrcpyWindowPositions`（默认 `{}`）、`EditorWindowW/H`（默认空，打开时居中）。

## 本轮收口：单窗口通知栈 + 全量设置页（2026-12-25 批测二）

- **单窗口 ToastStackWindow（`ui/toast.slint`、`src/toast.rs`）**：全部活动卡片由同一个透明无框顶层窗口承载（单次渲染帧合成，动画期间不再逐帧 `SetWindowPos`）；窗口仅在增删卡片/高度变化时调整几何；卡片的 y 让位、弹出（opacity + y +24→0，280ms 弹性）与退出（opacity + x +36，180ms）全部交给 Slint 原生 animate；窗口收缩延迟到让位动画结束后一次性完成
- **常驻分区与 replace_key**：`sticky` 卡片（发送中）固定在最底部常驻区，多条并发在底部常驻区按先后堆叠，不被普通通知顶走；完成后保持槽位倒计时直至淡出；`replace_key` 同类状态卡片原地更新并重置倒计时（scrcpy 状态统一用 `scrcpy_state`）
- **发送中 MD3E 变形加载卡片**：`--send` 0ms 立即弹出常驻卡片，左侧 36x36 图标位为圆角形状柔和变形 + 缓慢旋转的加载动画（650ms 形态切换 / 2600ms 旋转，无老式细圆环），下方线性不确定进度条，副文案显示文件名与大小；后台线程执行 `kdeconnect-cli --share`，完成后同一卡片原地 220ms 过渡到浅绿成功容器 + 弹性 ✓ 图标（失败浅红错误容器），开始 `SendSuccessMs` 倒计时；命令行进度卡受 `SendShowProgressCard` / `SendPinProgressBottom` 控制，完成播放提示音受 `SendSoundEnabled` 与全局静音约束
- **全窗口前台恢复（`src/theme.rs`、`src/main.rs`）**：新增 `bring_window_to_front(hwnd)`（最小化/隐藏先 `SW_RESTORE`，TOPMOST→NOTOPMOST 瞬态抬升 + 短时 AttachThreadInput + BringWindowToTop + SetForegroundWindow），settings/history/editor 首次与复用 show 后均调用；编辑窗实例持久保存并显式报告创建/show 失败；标题栏图标改为资源失败时回退同目录/assets 的 16/32 图标文件、双 WM_SETICON + class icon + 延迟 120ms 校准
- **通知历史搜索框（`ui/history.slint`）**：纯白圆角 40px 容器，整块区域点击可聚焦，占位符不拦截点击；点击窗口空白 / 点击行 / Esc 自动 clear-focus
- **设置窗口**：支持拖动边缘缩放（`preferred-width/height` + min 720x520，关闭时保存 `SettingsWindowW/H` 并在下次打开居中恢复）；`投屏`/`画质与控制`/`通知卡片`/`应用与跳转`/`KDE Connect` 5 个标签页全量补齐真实读写配置项（含 ADB 刷新/选择、adb/scrcpy/syncthing/kdeconnect-cli 文件浏览、文件夹监控、通知权限状态与重新申请/打开系统设置、WatchedApps 开关+自定义行、点击卡片默认行为、KDE 发送进度/失败时长/提示音、右键 SendTo 快捷方式检测与一键修复、测试发送状态卡片、打开 KDE Connect）
- **多设备投屏共存（`src/scrcpy.rs`）**：按 normalized serial 维护 `HashMap<String, ScrcpyInstance>`，启动第二台不关闭第一台；同一 serial 已运行则恢复/置顶；`AllowMultiScrcpy=false` 时恢复单实例；退出/重启时 `shutdown_all()` 统一清理托管子进程；`AdbPath` 可单独指定 adb.exe
- **WinRT 通知接管修复（`src/notif_watch.rs`）**：同时用 DisplayName 与 AppUserModelId 做大小写不敏感归一化匹配（兼容 `KDE Connect` / `kdeconnect` / `Telegram` / `AyuGram`）；持续 `GetNotificationsAsync` 轮询 + NotificationChanged 唤醒双保险；权限未授权/不支持/异常通过 channel 弹一次提示并写入 `%TEMP%\md3-notify-rust-notif.log`；元数据或文本字段为空不丢弃整条通知；WatchedApps 保存后热更新
- **新增配置字段（均 `#[serde(default)]` 兼容旧配置）**：`AllowMultiScrcpy`、`AdbPath`、`ReplaceSameKeyToast`、`PinStickyToastBottom`、`DisableAnimations`、`CardWidthPx`、`FolderClickAction`、`ClipClickAction`、`SendFailureMs`、`SendShowProgressCard`、`SendPinProgressBottom`、`SendSoundEnabled`、`KdeconnectCliPath`、`SettingsWindowW/H`

## 本轮合并修复与视觉铁律（2026-12-25 实机批测）

### 功能修复
- **scrcpy 冷启动（`src/scrcpy.rs`、`src/main.rs`）**：`ScrcpySerial` 非空且参数未含 `-s/--serial/-d/-e` 时追加两个独立参数 `["-s", serial]`；`ScrcpyArgs` 按命令行拆分为独立 `.arg()`；`current_dir` 设为 `scrcpy.exe` 所在目录；捕获 `stderr`（边读边缓冲不依赖 EOF），若启动后3秒内非0退出立即弹错误卡片并显示关键报错行（如 `Multiple (2) ADB devices`）；`ScrcpyExePath` 支持去引号与目录路径
- **KDE Connect（`src/send_to_phone.rs`、`src/main.rs`）**：`--list-devices` 与 `--list-available` 交叉判定在线/离线；解析正则对齐 `^\s*-\s+(.+?):\s+([0-9a-fA-F]{16,}|[0-9A-Za-z_\-]{12,})\b`（兼容中文状态文字与含冒号设备名）；界面清理 `UTF-8 + CREATE_NO_WINDOW` 等开发术语
- **剪贴板独立编辑窗（`ui/editor.slint`、`src/main.rs`）**：按需创建、关闭即销毁；点击剪贴板卡片或历史剪贴板条目主体打开多行编辑（Ctrl+Enter 保存并复制 / Esc 关闭 / 取消 / 保存并复制）；历史 Copy 按钮仍一键直接复制；关闭后回收工作集
- **文件夹监控可视化（`ui/settings.slint`、`src/settings.rs`、`src/main.rs`）**：`应用与跳转` 新增 `WatchFoldersEnabled`、`WatchFoldersIncludeSubdirs`、监控目录多行编辑与「＋ 浏览添加…」原生 `IFileOpenDialog` 文件夹选择框；应用/保存后热重建 watcher
- **托盘右键菜单（`src/tray.rs`、`src/main.rs`）**：一级平铺「打开手机投屏 / 投屏指定设备 ▸（后台异步刷新 `adb devices -l`，显示 `Mi MIX 2 (USB)`、`KB2000 (无线) [主力机]`，无设备显示禁用「未检测到设备」）/ 连接时自动投屏」→ 分隔线 →「查看通知记录 / 通知开关 ▸（暂停剪贴板通知、暂停其它通知、静音提示音，实时生效并持久化）/ 测试其它通知卡片」→ 分隔线 →「设置... / 外部工具 ▸ / 定时关机 ▸ / 系统 ▸（开机自启、打开安装/配置目录、打开配置文件、重启程序、分隔线、清空通知历史）/ 退出」；保留左键直接切投屏
- **窗口图标（`src/theme.rs`、`src/main.rs`）**：`apply_default_window_icon` 通过 `LoadImageW` 按当前系统尺寸分别加载 `ICON_BIG`/`ICON_SMALL`（优先 EXE 嵌入资源 ID 1，回退 `assets/app_icon.ico`）并 `SendMessageW(WM_SETICON)` 设置；设置/历史/编辑窗口显示与复用后均校准

### 全局视觉铁律（`ui/theme/tokens.slint` 等）
- Light 有卡片页背景 `#F2EDF7`、卡片/分组项/历史列表项/Toast/Select 下拉/关机胶囊纯白 `#FFFFFF`；Dark 背景 `#141218`、卡片 `#211F26`；底栏背景与页面融合、零顶线
- 零 1px 外框/分隔线/静止阴影；悬浮层极轻单层阴影：静止 `offset_y 2 / blur 8`（Light `#00000014` / Dark `#00000052`），Toast hover `offset_y 4 / blur 12`（Light `#0000001F` / Dark `#00000066`）
- 设置分组项独立圆角（单行12 / 首项上12下4 / 中间4 / 末项上4下12），组内 gap 2px、组间 12px；单行 min-height 48（pad 8）、双行 58（pad 9，副说明最多2行 elide）；左右 padding 16、右侧控件贴合同一右缘；滚动区 padding 16/12/16/16
- 底栏固定 56px，左右 20px，label-small 11/400 提示 + 右侧 34px 高、radius 17、水平 padding 16、gap 8 的「取消（Text）/应用（Tonal）/保存（Filled）」按钮
- 单行 TextField/Select 无边框圆角块：宽 220、高 36、radius 8、padding 12、字号 13、左对齐垂直居中；常态 `field-bg`（Light `#F2EDF7` / Dark `#18161C`），Focus 1.5px primary，错误 1.5px error

### MD3E 动画（纯 Slint 1.19.1 + Rust）
- **Toast**：弹出 `opacity 0→1 140ms` + `y +20→0 320ms cubic-bezier(0.27,1.06,0.18,1.0)`；退出 `opacity 1→0 + x 0→+36px 180ms cubic-bezier(0.3,0,0.8,0.15)`，190ms 后销毁；Rust tick 16ms 阻尼插值 `current_y→target_y`；悬停暂停倒计时 + 阴影 150ms + × 120ms 渐显
- **Switch**：`knob-x 8↔24`（按住 2/22）、`knob-size 16↔24`（按住 28）、轨道/滑块色 4 项过渡（220ms 弹性 + 180ms 色彩）
- **Tabs**：单一绝对定位指示条，`x/width` 260ms 弹性滑动
- **Button / History 行**：StateLayer hover 0.08（100ms）、press 0.10（80ms）+ 圆角形变（220ms）；Copy 按钮点击切勾选 `check` + primary 色保持 1200ms 再淡回
- **Select**：下拉菜单 `opacity 0→1 120ms` + `y -6→0 200ms`
- **Shutdown Pill**：弹出/关闭 `opacity + y ±12px`（260ms / 180ms）
- **FocusRing**：仅 `keyboard-focus-mode && has-focus` 显示，opacity 100ms 过渡
- 动画验证：无头 Slint 1.19.1 软件渲染实际连续帧见 `md3-notify-animations-proof.gif` / `md3-notify-animations-contact-sheet.png`

## Phase 4 实机首测修复（2026-12-25）

- **标签页布局（`ui/components/tabs.slint`）**：标签栏占满宽度并用 `HorizontalLayout` 等分排列，每个标签内部独立水平居中，修复标题全部重叠在左上角；Primary 指示条按当前标签内容宽度居中跟随
- **设置窗口滚动与行高（`ui/settings.slint`）**：
  - 标签页内容放入 `ScrollView`，设置 `content-width: self.visible-width`、`content-height: tab-content.preferred-height`（`viewport-height` 在 Slint 1.19 的非弃用别名即 `content-height`），底部操作栏固定在窗口底部
  - `SettingRow` 保持 `min-height: 56px` 并加 10px 上下内边距，副文案换行时自动撑高，不再压到分隔线
  - 输入框 / 下拉框显式布局尺寸，修复右侧控件空灰问题
- **通知卡片高度与堆叠（`ui/toast.slint`、`src/toast.rs`）**：
  - 卡片高度由内容行 `preferred-height` 自动撑开（最小 68px、上下 padding 24px），两行正文不再穿透下边框；窗口固定 104px 高，底部停靠时卡片在窗口内底对齐
  - 堆叠统一以 360px 基准宽绕中心缩放（depth0=1.0、depth1=0.94、depth2=0.88…），最新卡片在最上层且更宽，后卡仅整齐露边
- **scrcpy 自动启动（`src/scrcpy.rs`）**：未找到运行中窗口时按 `ScrcpyExePath` → 程序目录 `scrcpy\scrcpy.exe` → `PATH` → 常见目录查找 `scrcpy.exe`，用 `ScrcpyArgs`（含 `ScrcpySerial`）+ `CREATE_NO_WINDOW` 自动拉起并提示「正在启动投屏」；找不到时提示在设置中指定 `ScrcpyExePath`
- **Syncthing 查找与错误提示（`src/syncthing.rs`、`src/main.rs`）**：增加 `%LOCALAPPDATA%\Programs\SyncTrayzor`、`%APPDATA%\SyncTrayzor` 等常见路径；启动失败/未找到时弹出明确错误卡片；点击「打开 Syncthing 控制台」时若未运行会先尝试拉起并等待 Web 端口就绪，失败直接报错，不再让浏览器显示 `ERR_CONNECTION_REFUSED`
- **托盘结构（`src/tray.rs`）**：`Syncthing ▸` 与 `Sunshine ▸` 收进同一一级子菜单 `外部工具 ▸`，后续第三方工具统一放这里
- **内存收口（`src/theme.rs`）**：设置/历史窗口销毁及通知卡片全部收空后调用 `SetProcessWorkingSetSize(GetCurrentProcess(), -1, -1)` 回收冷工作集
- **悬浮窗体验（`src/theme.rs`、`src/toast.rs`、`src/shutdown.rs`）**：Toast 与倒计时胶囊显示后设置 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` 并移除 `WS_EX_APPWINDOW`，通过 `SetWindowPos(SWP_FRAMECHANGED \| SWP_NOMOVE \| SWP_NOSIZE \| SWP_NOZORDER \| SWP_NOACTIVATE)` 生效，不进入任务栏 / Alt+Tab，也不抢输入焦点
- **可执行文件图标（`build.rs`）**：Windows 构建时通过 `embed-resource` 将 `assets/app_icon.ico` 编译进 `md3-notify.exe` 图标资源，任务管理器、Argus 及设置/历史窗口任务栏显示蓝色铃铛图标
- **托盘左键（`src/tray.rs`、`src/main.rs`）**：`with_menu_on_left_click(false)` 关闭左键弹菜单，监听 `TrayIconEvent::Click(Left, Up)` 直接切换投屏，右键仍弹出托盘菜单
- **彻底隐藏任务栏按钮（`src/theme.rs`）**：Toast / 关机胶囊显示后按 `SW_HIDE` → 改 `GWL_EXSTYLE`（`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`，移除 `WS_EX_APPWINDOW`）→ COM `ITaskbarList::HrInit()+DeleteTab(hwnd)` → `SetWindowPos` → `SW_SHOWNOACTIVATE` 重新显示
- **通知竖向等距排列（`ui/toast.slint`、`src/toast.rs`）**：取消缩放重叠，固定360px卡片宽、竖向等距排列，悬停暂停倒计时；窗口高度严格等于卡片 `preferred-height` + 上下各16px安全边距（392px 宽窗口），统一图标/文本内边距布局
- **历史窗口（`ui/history.slint`、`src/main.rs`、`src/config.rs`）**：移除内容区关闭按钮，修复搜索栏图标与占位文字对齐；列表项严格3列（图标 / 弹性文本列 / 右侧固定32px Copy 按钮）；新增 `HistoryWindowX/Y/W/H` 记住窗口位置与大小，下次打开恢复并钳制在工作区内
- **PixPin 临时文件（`src/folder_watch.rs`）**：忽略「媒体/文档后缀 + `.` + 4–10位字母数字随机后缀」临时文件（如 `foo.png.RSqJxM`），并在事件后延迟250ms确认文件仍存在再入库弹窗
- **输入框细节（`ui/components/text_field.slint`）**：单行 `TextInput` 高度40px 且垂直居中、左右内边距12px、默认 1px `outline-variant` 边框，聚焦2px primary
- **任务栏隐藏终极方案（`src/theme.rs`）**：启动时创建不可见零尺寸 `WS_POPUP` owner 窗口（`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`），Toast / 关机胶囊显示时绑定 `GWLP_HWNDPARENT` 并确保 `CoInitializeEx(COINIT_APARTMENTTHREADED)`（接受 `S_OK`/`S_FALSE`/`RPC_E_CHANGED_MODE`）后执行 `ITaskbarList::DeleteTab`，配合 `SW_HIDE → SetWindowPos → SW_SHOWNOACTIVATE`
- **通知卡片动作（`src/toast.rs`、`src/main.rs`、`src/scrcpy.rs`）**：保留 `kind/target_path/full_text/source`；`folder` 点击 `explorer.exe /select`（文件移动则打开父目录），`clip` 点击写入剪贴板并抑制自触发通知，`notif` 点击优先唤起来源应用（如 Telegram）或已有 scrcpy 窗口；右上角 `×` 仅关闭卡片不执行动作
- **历史窗口布局对齐（`ui/history.slint`）**：搜索图标（左16px）与 TextInput 同处一个居中 `HorizontalLayout`；ListView 内容宽度锁定视口宽度，每条根容器 `width: 100%`，严格3列（40px 图标 / 弹性左对齐文本列 / 紧贴右边线的36px Copy 按钮）
- **标签页/设置页居中（`ui/components/tabs.slint`、`text_field.slint`）**：使用 `cross-axis-alignment: center` 修正 Slint 中 `alignment` 仅控制主轴的问题；标签图标+文字同一居中 `HorizontalLayout { spacing: 6px }`；输入框文本/占位符均 `horizontal-alignment: left` + `vertical-alignment: center`
- **托盘分组（`src/tray.rs`、`src/main.rs`）**：`投屏 ▸`（显示/隐藏、重新启动）、`通知 ▸`（通知历史、清空通知历史）、`外部工具 ▸`（Syncthing / Sunshine）、`系统 ▸`（设置、开机自启勾选读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`、打开安装/配置目录、打开配置文件、重启程序、定时关机、退出）

### Slint 渲染后端说明

- 当前 `Cargo.toml` 使用 **最小 features（`default-features = false`）**，默认只编入 **femtovg（OpenGL）**，**未编入 skia / software / accessibility / system-tray**（`cargo tree --target x86_64-pc-windows-gnu -e features` 可核对）；`Cargo.lock` 随之移除 282 行未使用依赖，明显缩小 exe 与常驻映射。
- 默认发行包不再同时携带 software 渲染器；旧环境变量 `SLINT_BACKEND=software/sw` 会被忽略并回退到 femtovg，避免后端选择失败。
- 需要软件渲染（省 GPU 驱动常驻内存）时通过 Cargo feature 构建专用精简包：
  ```powershell
  cargo build --release --locked --no-default-features --features renderer-software
  ```
  （此时软件渲染与 RDP 会话下 `src/theme.rs` 会自动关闭 `drop-shadow`；需同时保留两种渲染器时使用 `--features "renderer-femtovg renderer-software"` 并通过 `SLINT_BACKEND` 选择。）

## Phase 4：全量 MD3E 确定性换皮

- **精确 Token（`ui/theme/tokens.slint`）**：MD3E Light/Dark 配色（含成功/错误扩展色）、10项 ShapeScale + 语义圆角、15项 TypeScale（含 Emphasized）、7项 Spacing、StateLayer 透明度、L1–L5 单层 Elevation 公式与阴影色、FocusRing 参数、Motion 时长与曲线说明
- **共享组件（`ui/components/`）**：
  - 新增 `typography.slint`（`MdText` + 15 个字阶组件）、`icon.slint`（`MdIcon` 24px 图标集）、`state_layer.slint`（StateLayer + FocusScope）、`focus_ring.slint`（仅 `keyboard-focus-mode && active` 显示 3px `Theme.secondary` 无填充）、`progress.slint`（线性不确定进度条）
  - 重写 `button.slint`（S/XS/M、Filled/Tonal/Outlined/Text/Elevated、Connected ButtonGroup、IconButton）、`card.slint`、`switch.slint`、`tabs.slint`、`text_field.slint`、`text_area.slint`、`select.slint`
  - 禁用已废弃 M3 语义（无 SegmentedButton / NavigationDrawer / 无限旋转圆环），无冗余文字角标，统一左侧图标
- **系统字体与深浅主题（`src/theme.rs`）**：
  - 系统字体适配已迁移到 `FollowSystemFont` 开关 + `src/system_font.rs`（见顶部 v0.5.3 说明），默认关闭保持 Slint 原始默认字体
  - 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`（0=Dark / 1=Light / 失败 Light）注入 `Theme.dark`，主循环每2秒热更新主题
  - 软件渲染（`SLINT_BACKEND` 含 software/-sw/sw、RDP 会话）自动将 `Theme.enable-shadows = false`
- **键盘焦点模式**：`Theme.keyboard-focus-mode` 全局默认 `false`；非修饰键 KeyPress 置 `true`，鼠标/触控按下置 `false`；FocusRing 仅在键盘模式且控件聚焦时显示
- **独立窗口 DWM 圆角（`src/theme.rs` `apply_dwm_round_corners`）**：通过 `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)` 为按需创建的 history / settings 窗口启用 Win11 原生圆角，不在 Slint 根布局画假透明留白
- **业务页面重写**：
  - `ui/toast.slint`：360px 视觉卡 + 四周16px安全边距 = 392px 宽窗口；纯白/深色 #211F26 无边框，静止 2/8 阴影、hover 4/12 阴影（150ms 过渡）与右上角 × 渐显（120ms）；弹出 opacity 140ms + y 320ms 弹性，退出 opacity + x +36px 180ms，190ms 后销毁
  - `ui/history.slint`：MD3E 搜索框 + 3-slot 分组列表（56/72/88）、外角 12 / 内角 4（hover/focus 过渡 12）、右侧仅 32x32 Copy IconButton；示例折叠保留完整正文操作
  - `ui/settings.slint`：5标签页 MD3E 布局（pad 20、tabs 48、内容上距 16、设置行 min-h 56 + 1px 分隔线、分组 outlined card）
  - `ui/shutdown_pill.slint`：固定高40、radius 9999、pad 0 12 0 16、gap 8、表面容器高 + 1px outline-variant + L2、图标18（预警 tertiary）、等宽 label-large、28x28 取消 IconButton
- **默认视觉配置**：`TopOffsetPx=16`、`EdgeOffsetPx=16`、`CornerRadius=12`、`ToastGapPx=8`、`ShadowMarginPx=12`

## Phase 3 新增

### 共享主题与组件（`ui/theme/`、`ui/components/`）
- `ui/theme/tokens.slint`：集中定义 MD3 颜色、ShapeScale 圆角、间距、字阶、StateLayer 透明度、动效时长等 token
- `ui/components/`：`button.slint`、`card.slint`、`text_field.slint`、`text_area.slint`、`switch.slint`、`tabs.slint`、`select.slint`，供设置窗口 / 历史窗口 / 通知卡片 / 关机胶囊复用；后续替换精确 MD3E 数值只需改 `tokens.slint`
- `build.rs` 一并编译 `ui/toast.slint`、`ui/history.slint`、`ui/settings.slint`、`ui/shutdown_pill.slint`

### 5标签页 MD3 设置窗口（`ui/settings.slint`、`src/settings.rs`）
- **按需创建、关闭销毁**：仅在点击托盘「设置」时创建窗口，启动不预热；原生标题栏关闭或「取消 / 保存」后由主循环释放窗口引用
- 5个标签页：
  - `投屏`：主设备序列号、自动投屏、息屏 / 常亮 / 关屏幕、置顶、无边框、全屏、禁屏保、显示点按、窗口高度 / 标题、scrcpy 路径、全局热键
  - `画质与控制`：编码 / 音频 / 鼠标键盘等开关、最大尺寸、最大帧率、`--video-bit-rate`（提示如 `15M`）、`--render-driver` 下拉、编码器 / 音频源 / 方向 / 键鼠模式 / 快捷键修饰、扩展参数
  - `通知卡片`：卡片位置、圆角、偏移、`剪贴板通知停留 (ms)`、`其它通知停留 (ms)`、最大堆叠数、卡片间距、`历史记录上限 (HistoryMaxItems)`（默认50）、`其它通知播放提示音`、剪贴板提示音与提示音文件
  - `应用与跳转`：监听应用列表、SyncTrayzor 文件夹、Telegram 路径、Syncthing 路径 / Web 地址 / 自启开关
  - `KDE Connect`：设备下拉、DeviceId / 设备显示名、发送成功卡片时长；**设备下拉只在切换到本页时异步懒加载**（后台线程调用 `kdeconnect-cli`，UTF-8 + `CREATE_NO_WINDOW`，兼容 Store 版 `WindowsApps` 路径），支持手动刷新
- 底部按钮：**取消**（不保存并关闭）、**应用**（保存并立即生效，不关窗）、**保存**（保存并关闭）
- 「应用 / 保存」热更新卡片栈、历史上限、Syncthing 路径与 Web 地址；全局热键与监听应用列表提示下次启动生效

### 零黑框「发送到手机」（`src/send_to_phone.rs`）
- 原生 Rust 调用 `kdeconnect-cli`（`CREATE_NO_WINDOW` + UTF-8 管道），替代会闪黑框的 `.bat`
- 命令行模式：`md3-notify.exe --send <file>`（兼容 `--send=<file>` 与多文件），供右键「发送到 → 发送到手机」快捷方式调用；单设备自动选择并回写 `DeviceId` / `DeviceLabel`，多设备需先在设置中选择
- 发送成功弹出 MD3 绿色卡片（停留 `SendSuccessMs`）并自动退出；失败弹出错误卡片；不常驻托盘、不重复启动实例
- 查找 `kdeconnect-cli` 顺序：`PATH` → `%LOCALAPPDATA%\Microsoft\WindowsApps` → `Programs` / `Program Files` 常见路径

### 定时关机与倒计时悬浮胶囊（`src/shutdown.rs`、`ui/shutdown_pill.slint`）
- 托盘 `系统 ▸` 加入 `定时关机 ▸` 子菜单：1 / 5 / 15 / 30 分钟、1 / 2 小时、立即关机（原生确认框）、取消关机；菜单标题同步显示实时剩余时间
- 启动后在主显示器工作区（SPI_GETWORKAREA）右下角显示无边框置顶、Theme.page-bg 背景色的悬浮胶囊：高30、圆角15、单行14px秒表图标+14px间距对齐的 monospace 倒计时文本，无关闭按钮；叠加 WS_EX_TRANSPARENT | WS_EX_LAYERED 全局鼠标穿透，不拦截底层操作；剩余不足5分钟图标切换 Theme.error；最后60秒弹出一次提醒卡片
- 倒计时由本程序管理，到期以 `CREATE_NO_WINDOW` 调用 `shutdown.exe /s /t 0`；应用退出 / 重启 / 取消时销毁胶囊与计时器，不遗留系统关机计划

### Rust 专用安装脚本（`installer.rust.iss`）
- 独立的 Inno Setup 6 配置，不修改 `main` 的 `installer.iss`
- **两种发行版本**（共用同一 AppId / 安装目录，可覆盖升级或相互切换）：
  - **完整版 Full**（`/DMyAppEdition=Full`，默认完整版）：输出 `MD3Notify-Rust-Full-Setup-v{版本}.exe`，额外集成最新 scrcpy（`{app}\scrcpy\scrcpy.exe`）与 Syncthing（`{app}\syncthing.exe`），第三方许可放入 `{app}\scrcpy\LICENSE.txt` 与 `{app}\licenses\`。
  - **精简版 Slim**（`/DMyAppEdition=Slim /DBuildSlim=1`）：输出 `MD3Notify-Rust-Slim-Setup-v{版本}.exe`，不附带 scrcpy / Syncthing，程序自动查找本机已有版本；从完整版换装精简版时 `[InstallDelete]` 自动清理 `{app}\scrcpy` 与 `{app}\syncthing.exe`。
- 升级前 `taskkill /F` 结束 `md3-notify.exe`、`scrcpy.exe`、`adb.exe`、`syncthing.exe`（`SW_HIDE`）
- 自动创建 `发送到 → 发送到手机.lnk`（指向 `md3-notify.exe --send`），卸载时清理
- 安装目录沿用 `{localappdata}\MD3Notify`，可直接复用已有 `md3_config.json`

## Phase 1 + Phase 2 已包含

### 基础能力（Phase 1）
- **零 WebView 原生弹窗**：`ui/toast.slint` 无边框、置顶、透明背景的 Material Design 3 圆角通知卡片，支持点击关闭与定时隐藏
- **配置兼容（`src/config.rs`）**：兼容现有 `md3_config.json` 的所有字段，使用 `#[serde(default, rename_all = "PascalCase")]` + `#[serde(flatten)]` 保留原有 `_说明_*` 注释键及扩展字段
- **历史记录轻量化（`src/history.rs`）**：读写同目录 `notify_history.json`，**无启动预热**，默认上限 **50条**（`HistoryMaxItems`），字段同构（`Time / Kind / Source / Title / Body / Full / TargetPath`），先写临时文件再原子替换
- **原生文件夹监控（`src/folder_watch.rs`）**：`notify`（`ReadDirectoryChangesW`）监控配置目录，过滤 `.tmp` / `.crdownload` / `.part` / `.opdownload` / `.syncthing.*` / `~$*`，4秒窗口防抖去重，新增文件写入历史（`kind="folder"`）并弹出卡片
- **系统托盘（`src/tray.rs`）**：复用 `assets/app_icon.ico` / `assets/app_icon_hidden.ico`，无控制台黑框

### 事件驱动与常驻能力（Phase 2）
- **剪贴板事件监听（`src/clipboard_watch.rs` + `src/msg_window.rs`）**：
  - 隐藏消息窗口 + `AddClipboardFormatListener` 监听 `WM_CLIPBOARDUPDATE`（事件驱动，不轮询），经 channel 交由主线程 `poll_timer` 处理
  - 去重：忽略空文本与连续相同文本；复用 `ClipDisplayMs` / `ClipSoundEnabled` 弹出卡片并写入历史 `kind="clip"`（预览单行截断，`Full` 保留完整正文）
- **WinRT 通知监听（`src/notif_watch.rs`）**：
  - 后台线程使用 `UI_Notifications_Management::UserNotificationListener`，`NotificationChanged` 事件经 channel 交由主线程
  - 启动时记录现有通知为已见，只对之后新增的通知弹卡片；复用 `WatchedApps` 大小写不敏感过滤（为空不过滤）
  - 复用 `NotifDisplayMs`、`NotifSoundEnabled` / `NotifSoundFile`（相对路径按程序目录解析，缺失回退系统默认提示音）；写入历史 `kind="notif"`
- **按需历史窗口（`ui/history.slint`）**：
  - 仅在第一次点击托盘「通知历史」时创建窗口并读取 `history.items()`；关闭后由 `poll_timer` 释放引用
  - 卡片显示类型 / 来源 / 时间 / 摘要；点击剪贴板或通知条目复制正文，点击文件夹条目用 `explorer.exe /select,"<path>"` 定位文件
- **scrcpy 秒显秒隐与全局热键（`src/scrcpy.rs`）**：
  - `EnumWindows` 识别 `scrcpy.exe` 顶层窗口，用 `ShowWindow` / `SetForegroundWindow` 切换显隐（不断开投屏）
  - 隐藏消息窗口 + `RegisterHotKey` 绑定 `ToggleHotkey`（默认 `Alt+.`），经 channel 触发切换
  - 隐藏态通过 `TrayIcon::set_icon` 切换 `assets/app_icon_hidden.ico`，恢复后切回 `assets/app_icon.ico`
- **Syncthing 轻量化托管（`src/syncthing.rs`）**：
  - 不重写 Syncthing 协议，只静默拉起 / 关闭本地现有 `syncthing.exe`：`--no-browser --no-console` + `CREATE_NO_WINDOW`
  - 沿用用户原有配置目录与设备配对（默认 `%LOCALAPPDATA%\Syncthing`；检测到 SyncTrayzor 等非默认目录时自动 `--home=<dir>`）
  - 托盘 `外部工具 ▸ Syncthing ▸` 子菜单：「启动 / 停止 Syncthing」「打开 Syncthing 控制台」（默认浏览器打开 `SyncthingWebUrl`）
  - 退出时优先调用本地 REST API `/rest/system/shutdown` 优雅关闭子进程，超时再强制结束
- **`外部工具 ▸ Sunshine ▸` 增强（`src/sunshine.rs`）**：
  - 服务状态探测（`QueryServiceStatusEx`，普通权限），菜单首项显示「运行中 / 已停止 / 已暂停 / 切换中 / 未安装 / 未知」，每2秒刷新
  - 仅点击服务控制时通过 `ShellExecuteW("runas")` 提权，主程序不常驻管理员权限
- **通知卡片交互增强（`src/toast.rs` + `ui/toast.slint`，纯 Slint 原生）**：
  - **sonner 式多卡片堆叠**：多条通知层叠缩进，悬停时平滑展开为竖向列表并暂停自动消失计时，移开后收拢恢复计时
  - **floating-ui 式贴边防裁切**：每次显示前读取目标显示器可用工作区（`MonitorFromPoint` + `GetMonitorInfoW(rcWork)`，回退 `SPI_GETWORKAREA`），按 DPI 缩放钳制坐标，多屏 / 负坐标 / 任务栏均不裁切

## 配置字段

Phase 3 / Phase 4 未新增配置字段，复用现有 `AppConfig` 全部字段（Phase 4 仅更新下述视觉默认值：`TopOffsetPx=16`、`EdgeOffsetPx=16`、`CornerRadius=12`、`ToastGapPx=8`、`ShadowMarginPx=12`）。Phase 2 新增字段：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `HistoryMaxItems` | `50` | 历史记录上限（无启动预热） |
| `SyncthingExePath` | `""` | 本地 `syncthing.exe` 路径；留空按程序目录 → `PATH` → 常见安装位置自动查找 |
| `SyncthingWebUrl` | `"http://127.0.0.1:8384"` | Syncthing Web 控制台地址 |
| `AutoStartSyncthing` | `false` | 启动时是否自动静默拉起本地 `syncthing.exe` |

设置窗口还覆盖现有 `ToggleHotkey`、`ScrcpyArgs`、`ClipDisplayMs`、`NotifDisplayMs`、`SendSuccessMs`、`DeviceId`、`DeviceLabel`、`WatchedApps` 等字段。

## 构建与产物
- `.github/workflows/build-rust.yml` 在 `windows-latest` 上执行 `cargo build --release --locked || cargo build --release`，Artifact 名称 `md3-notify-rust-windows-x64`
- 产物包含 `md3-notify.exe`、`app_icon.ico`、`app_icon_hidden.ico`、`pixel_warm_soft.wav`
- 本地检查：`cargo check --target x86_64-pc-windows-gnu`（0警告）；完整链接由 windows-latest CI 完成
- **公开发布规则（`.github/workflows/release-installer.yml`）**：推送 `v*` 标签（要求与 `Cargo.toml` 版本一致且为 `x.y.z`）自动在 `windows-latest` 构建 release、抓取最新官方 scrcpy win64 与 Syncthing windows-amd64、生成完整版与精简版两个 Inno Setup 安装包，静默安装冒烟测试（完整版校验内置工具、精简版覆盖完整版校验清理），输出 `SHA256SUMS.txt` 并创建公开 GitHub Release（同时上传 workflow Artifact `MD3Notify-Rust-Installers-v{版本}`）。`workflow_dispatch` 仅构建验证、不发布。发布说明模板在 `.github/release-notes-rust.md`。
- 本地手动打包：将 release 的 `md3-notify.exe` 放到 `dist\` 后，用 Inno Setup 6 编译 `installer.rust.iss`（`/DMyAppVersion=... /DMyAppEdition=Full|Slim`，精简版加 `/DBuildSlim=1`）。完整版需先在仓库根目录准备 `scrcpy\` 与 `syncthing\syncthing.exe`；精简版无需。

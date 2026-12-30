# MD3 Notify

简体中文 | [English](README.en.md) | [License](LICENSE)

**把 Windows 桌面通知、剪贴板编辑、TXT 查看、截图提醒、手机投屏、双向传文件、文件夹自动同步、串流服务开关和定时关机，收进一个好看又省内存的小托盘里。**

如果你同时用 **Windows 电脑 + 安卓手机**，它能把整个跨端体验串成一条龙：**电脑上看到手机消息通知，直接点一下卡片就能拉起手机投屏回复；传文件不用专门打开 LocalSend；同步文件夹不用再开臃肿打不开的 SyncTrayzor。**

**MD3 Notify（2.x）** 用纯原生 **Rust + Slint** 构建——**不套浏览器内核（无 WebView2 / Electron / Tauri / Qt），单个 exe 约 23 MB，零黑框、启动快、常驻轻（目标 10–35 MB 内存）**。

---

## 新手必看：这些功能分别是什么？电脑和手机各要装什么？

> **所有手机联动功能都是「按需选配」**——如果你只想用更漂亮的通知、剪贴板、TXT 和定时关机，什么额外软件都不用装。

| 想实现的功能 | 这些工具到底是干嘛的？ | 电脑端安装包自带吗？ | 手机端需要装什么？ |
| --- | --- | --- | --- |
| **美化通知 / 剪贴板 / TXT / 文件夹监控通知 / 定时关机** | MD3 Notify **本体自带**，装完就能用 | **自带**（完整版 / 精简版都有） | **不用装** |
| **手机投屏到电脑操控**（`scrcpy`） | 把手机屏幕低延迟投到电脑上，直接用鼠标键盘操控手机（支持**投屏时自动熄灭手机屏幕，关投屏才点亮**） | **完整版自带**（精简版需另装） | **不用装 App**；只需在手机「开发者选项」打开 USB 调试 / 无线调试 |
| **电脑手机双向同步文件夹**（`Syncthing`） | 自动双向同步自定义文件夹（例如手机截完图自动传到你指定的电脑盘符和目录）。*注：**SyncTrayzor** 只是以前给 Syncthing 套的老外壳，又臃肿又易坏，现在 **MD3 Notify 直接接管，不用再装 SyncTrayzor 了*** | **完整版自带**（精简版需另装） | 安装 **Syncthing**（推荐 Android 端的 Syncthing-Fork），扫码配对一次即可 |
| **手机消息弹窗 / 双向传文件 / 共享剪贴板**（`KDE Connect`） | 把手机消息推送到电脑弹窗（**点卡片直接打开/唤出投屏**）；**电脑⇄手机双向传文件**（日常可替代 LocalSend）；跨设备共享剪贴板 | **内置 Rust KDE Connect（设置页开启，实验）**，不装官方桌面版也能用；也可另装 [官方 Windows 版 KDE Connect](https://github.com/KDE/kdeconnect-kde) 作为回退 | 安装 **KDE Connect**（推荐 [Shizuku 版](https://github.com/fantasy467/kdeconnect-android-shizuku)，支持 Android 10+ 后台同步剪贴板） |
| **串流电脑游戏/桌面到手机**（`Sunshine`） | 在电脑上跑的开源游戏串流服务端。**MD3 Notify 不包含它**，只是把「启动 / 停止 / 重启 Sunshine 服务」做进托盘菜单，免得你每次去系统服务里找 | **不自带**，玩串流才需另装 **Sunshine** | 玩串流时在手机安装 **Moonlight**（不玩串流完全可以忽略） |

---

## 省了什么？一个 MD3 Notify 替代三个桌面软件

传统装法要分别装 **官方 KDE Connect 桌面端 + SyncTrayzor（Syncthing 外壳）+ scrcpy**，再装 MD3 Notify：4 套程序、3 个托盘/自启软件、一堆常驻进程。2.10.0 起完整版一个安装包全接管：

| 对比项 | 传统分开装 | MD3 Notify 2.13.0 完整版 | 省掉 |
| --- | --- | --- | --- |
| 安装包下载 | KDE Connect 97.9 MB + SyncTrayzor 92.6 MB + scrcpy 11.6 MB + MD3 Notify 精简版 10.6 MB ≈ 212.7 MB | 单个完整版 **30.05 MB** | **约 182 MB 下载** |
| 实际磁盘占用 | KDE Connect 解包约 566 MB + SyncTrayzor 解压约 227 MB + scrcpy 26 MB + MD3 Notify 24 MB ≈ 843 MB | MD3 Notify 24 MB + 内置 syncthing.exe 35 MB + scrcpy 26 MB ≈ 86 MB（内置 KDE 无额外文件） | **约 750 MB 磁盘** |
| 自启 / 托盘软件 | 官方 KDE Connect + SyncTrayzor + MD3 Notify = 3 个 | 只有 MD3 Notify 1 个 | **少 2 个自启软件、2 个托盘图标** |
| 常驻进程 | 官方 KDE Connect 3 个（kdeconnectd / kdeconnect-indicator / dbus-daemon）+ SyncTrayzor 及其运行时 + MD3 Notify | 内置 KDE 直接跑在 MD3 Notify 进程里，**0 个额外 KDE 进程**；Syncthing 只在需要时由 MD3 Notify 拉起 1 个 syncthing.exe | **少 3 个 KDE 常驻进程和整套 SyncTrayzor** |

- **用 Rust 重写了 KDE Connect 桌面端**：协议、配对、TLS、通知/剪贴板/文件互传全部原生实现，不再附带 97.9 MB 官方离线安装包，也不用安装占约 566 MB 的 Qt / KDE / DBus 桌面套件；设置页点一下开启即可，常驻进程和自启项都增加 0。
- **内置 Syncthing 管理**：不用再装 SyncTrayzor（便携包 92.6 MB、解压约 227 MB）；只保留必需的 `syncthing.exe`（35 MB，已打进 30 MB 完整版安装包），由 MD3 Notify 直接调 REST API 管理，少下载 92.6 MB、少占约 190 MB 磁盘、少一个托盘自启软件。
- **完整版一次打包 scrcpy + Syncthing + 内置 KDE**：不用分别下载、解压、填路径；scrcpy 和 Syncthing 只在用的时候启动，精简版更是只有 **10.6 MB**。
- **没有浏览器内核和重型外壳**：纯 Rust + Slint，无 WebView2 / Electron / Tauri / Qt / .NET，主程序 exe 约 24 MB，免管理员安装，覆盖升级保留配置。
- **顺带省掉的小工具**：TXT 查看/编辑可直接设为系统默认、剪贴板编辑、定时关机胶囊都内置；Sunshine 只做按需启动，不常驻、不自启。

---

## 下载与安装（完整版 vs 精简版）

前往 [Releases](https://github.com/fantasy467/md3-notify-windows/releases) 下载最新安装包（当前最新：**`v2.13.0`**）。

| 版本 | 安装包 | 适合谁 |
| --- | --- | --- |
| **完整版（新手推荐）** | `MD3Notify-Rust-Full-Setup-v2.13.0.exe` | 内置最新官方 **scrcpy v5.2** + **Syncthing v2.2.0**，装完即可用投屏和文件夹同步；手机通知/剪贴板/文件互传使用设置页的内置 Rust KDE Connect（无需安装官方桌面版） |
| **精简版** | `MD3Notify-Rust-Slim-Setup-v2.13.0.exe` | 不附带第三方工具；适合只需要通知/剪贴板/TXT/关机，或电脑已装好 scrcpy / Syncthing / KDE Connect 的用户 |

* **免管理员安装**：默认装到 `%LOCALAPPDATA%\MD3Notify`，自动添加资源管理器右键「发送到 → 发送到手机」。
* **无痛升级与切换**：两版共用目录，覆盖升级或互换时自动关闭旧进程并**完整保留配置与历史记录**（完整版换精简版会自动清理内置第三方工具）。
* **系统要求**：Windows 10（1809+）/ Windows 11（64 位）；Release 附带 `SHA256SUMS.txt` 校验文件。
* **从 1.x PowerShell 版升级**：请先退出并卸载旧版 1.x，再安装 2.x，避免出现两个托盘图标（旧版配置与历史可直接兼容读取）。

---

## 核心亮点与使用场景

### 1. 手机通知 → 点卡片秒开投屏（全程不摸手机）

* **KDE Connect 配对后**，手机收到的消息会自动推送到电脑，以 MD3E 圆润卡片弹出（主题色柔和背景、最长 12 行 / 1200 字，长消息看得全）。
* **点击这条手机通知卡片的联动闭环**：
  * 如果**还没开投屏** → **自动拉起 `scrcpy` 打开手机投屏**；
  * 如果**已经开了投屏（哪怕正隐藏在后台）** → **自动把投屏窗口唤出并置顶**！
  * 在电脑前看到重要消息，顺手点一下通知就能直接用键鼠回复；通知卡底部还能直接点手机通知自带的**动作按钮**（如前两个动作）或点「**回复**」在电脑上直接回消息（Ctrl+Enter 发送）。
* **通知撤回与手机分享**：手机清除通知时电脑卡片会同步撤回；手机分享文字/链接到电脑会弹卡片，文字点击复制、链接点击用默认浏览器打开。

### 2. 右下角托盘一键操控投屏（三色图标 + 完整 scrcpy 设置）

* **一键开关与秒显秒隐**：
  * 左键单击右下角托盘图标 → **开启投屏**；
  * 投屏显示中再点一下（或按 **`Alt + .`**）→ **把投屏窗口隐藏进后台（不断开连接）**；
  * 隐藏后再点一下 → **秒回前台**，随时摸鱼/回消息超顺手。
* **三态变色图标，状态一眼看懂**：
  * **蓝色**：没开投屏
  * **黄色**：投屏正在运行且窗口显示中
  * **红色**：投屏在后台保持连接但窗口已隐藏
* **内置完整 `scrcpy` 可视化设置项**（不用背命令行）：
  * 支持**投屏时自动熄灭手机屏幕，关闭投屏才重新点亮**、保持唤醒/亮屏、码率与固定码率 CBR、编码器、最大尺寸、帧率、渲染驱动、音频开关、剪贴板自动同步开关、键鼠与输入法等。
* **多机并存 & 精确记住位置**：支持多台手机同时投屏互不顶掉，右键可指定 USB/无线设备或开启「连接时自动投屏」；使用客户区坐标精准记住每台手机的窗口位置（`v2.6.1` 已修复反复开关向上漂移、遮挡标题栏的问题）。

### 3. 电脑 ⇄ 手机双向传文件（日常可替代 LocalSend）

* **电脑 → 手机**：不用专门打开 LocalSend 等扫描设备！在资源管理器任意文件上 **右键 → 发送到 → 发送到手机**：
  * **0ms 立即弹出常驻 MD3E 形变加载卡片**（显示文件名与大小），后台静默异步提交，零黑框、鼠标不卡转圈；
  * 发送中卡片标题会原地实时更新百分比（约每 2 秒刷新），完成后**同一张卡片原地变为绿色成功或红色报错提示**。
* **手机 → 电脑**：在手机相册、文件管理器或任意 App 里点**系统分享菜单 → 选 KDE Connect 发送到电脑**，同样能秒传到电脑上。
* **电脑 → 手机剪贴板**（可关）：电脑剪贴板文本变化时同步到在线手机；手机 → 电脑本来就会自动同步。
* 内置 KDE 设置页支持**接受/拒绝手机发起的配对、已配对设备管理（选发送目标、取消配对）、手动填手机 IP 探测、改设备名、接收目录、重启服务、打开日志与接收目录**；手机端流程见页顶引导卡。也兼容微软商店版 KDE Connect（回退到外部 CLI，默认折叠）。

### 4. Syncthing 双向同步文件夹（自定义目录，告别 SyncTrayzor）

* **内置 Syncthing 管理页**，直连本地 REST API（自动读取 `config.xml` 的 API Key，不用开浏览器），彻底替代老旧臃肿的 SyncTrayzor 外壳；本机 Device ID 支持点「二维码」弹窗展示，手机 Syncthing 扫码即可添加电脑。
* **自定义文件夹与路径**：想同步几个就加几个，每个都能**自由指定名称和电脑本地保存路径**（例如把「手机截图」同步到 `E:\截图`、把「手机录屏」同步到另一个盘的目录），支持一键立即重扫、暂停/恢复、编辑、移除（仅移出配置，**绝不删磁盘文件**）以及一键接受手机发来的共享请求。
* **双向同步 & 极速默认预设**：新建/接受文件夹默认套用「极速双向同步」（发送与接收、`Fs Watcher Delay = 1s`、无版本控制）——两边新增、修改、删除几乎秒级同步：
  * **断网/关机期间删了文件也没关系**：重连后会自动识别更早的删除标记并同步删除，**不会**把已删文件拉回来；
  * **想要「电脑删 → 手机也删，手机删 → 电脑保留」**：保持两边「发送与接收」，在电脑端编辑该文件夹时打开「**忽略删除（ignoreDelete）**」开关即可（极速预设默认关闭此项）。

### 5. 主题化 MD3E 通知、剪贴板 / TXT 编辑 & 桌面小工具

* **13 套浅一档 MD3E 预设主题**（默认云海蓝 + 极简黑白等）+ 深浅色自动切换；**普通通知卡片跟随主题色背景**（成功/错误保留绿/红），无边框、无分割线、极轻阴影。
* **高刷丝滑堆叠 & 点击穿透**：单窗口 8 个常驻槽位，8ms 显式阻尼动画（适配 120Hz 高刷屏），悬停暂停消失，透明空白区跨进程点击穿透不挡底层软件，不进任务栏/不抢焦点。
* **24 种原创提示音 + 独立来源管理**：手机、Telegram、AyuGram、SyncTrayzor、剪贴板、文件夹监控、文件传送、其它应用均可**独立开关、设定停留秒数与音效**（选完自动试听）；同类状态原地替换不刷屏，历史记录支持搜索与一键复制。
* **剪贴板编辑 & 默认 TXT 编辑器**：复制文字点卡片即可多行编辑（`Ctrl + Enter` 回写、长文本滚动、保存为 `.txt`），还可注册为 **Windows 默认 `.txt` 查看/编辑器**（支持 UTF-8/16/ANSI）。
* **截图/文件夹监控提醒**：自动过滤下载临时文件与 PixPin 等 `foo.png.随机后缀` 临时文件（不重复弹窗），新文件落盘后点卡片直接在资源管理器中选中它。
* **Sunshine 服务开关 & 定时关机胶囊**：托盘一键启停/重启 `SunshineService`（仅操作服务时提权）；定时关机带可拖动等宽数字倒计时胶囊（最后 60 秒预警变红），退出自动清理不留残余关机计划。
* **跟随系统界面字体（兼容 noMeiryoUI）**：默认关闭，开启后重启生效。

---

## 设置页结构（左侧 4 个分组 · 9 个页面）

点击托盘「设置...」即可图形化配置全部功能（支持拖动边缘缩放并记住大小，点「应用」立即生效）：

**首次使用不用查教程**：投屏、Syncthing、KDE Connect 三个页面顶部都有编号步骤的「第一次用？」引导卡，直接照着做即可；教程卡可点击标题栏右侧「收起」折叠，折叠状态会立即保存，下次打开设置页保持收起，需要时点「展开」即可看回步骤；KDE 页内置待配对请求接受/拒绝、已配对设备管理（设为发送目标、取消配对）、手动 IP 探测、设备名、接收文件目录与日志入口，外部 `kdeconnect-cli` 迁移到默认折叠的「高级/回退」里，不干扰新用户。

* **投屏与画面**：`投屏` / `画质与音频` / `窗口与控制`
* **通知与系统**：`通知卡片`（集中管理来源开关、时长、24 种音效、字号与 13 套主题）/ `系统与外观`（监控目录、通知接管、剪贴板与 TXT 文件关联、系统字体）
* **扩展服务**：`KDE Connect` / `Syncthing`
* **关于与支持**：`关于软件`（版本号、检查更新、GitHub Releases 入口、MIT 许可、项目主页、开源引用与第三方许可声明）/ `赞赏支持`

---

## 常见问题

**1. 卸载旧版 SyncTrayzor 会不会弄丢配对和同步文件夹？** 只要卸载时**不勾选删除 Syncthing 配置/数据目录**，再使用 MD3 Notify 完整版（或填入独立 `syncthing.exe` 路径），原有配对和文件夹会无缝保留，以后直接在设置页管理即可。

**2. 完整版和精简版怎么选？** 想装完就用投屏和文件夹同步选**完整版**；已经自行装好 scrcpy / Syncthing，或只用通知、剪贴板、TXT 编辑和定时关机，选**精简版**。

**3. KDE Connect 收不到 Google / Gemini 通知？** KDE Connect 安卓端默认把 `com.google.android.googlequicksearchbox` 放在黑名单里。在手机 **KDE Connect → 通知同步设置** 中搜索 `Google`，手动「取消勾选 → 再重新勾选」一次即可放行。

**4. 为什么通知卡片不出现在任务栏和 `Alt + Tab` 里？** 故意设计的无焦点浮层，防止打字或玩游戏时抢焦点；透明空白区也会自动点击穿透到下层窗口。

---

## 开发者与构建

<details> <summary>展开查看技术栈、模块结构、配置目录与构建命令</summary>

* **架构**：纯原生 Rust + Slint 1.19.1 + `windows-rs`（无 PowerShell / WPF / WebView2 / Electron / Tauri / Qt），单 bin 约 23.3 MB（`fat LTO` + Skia 抗锯齿渲染），内置 17 个官方 Material Symbols Rounded 矢量路径。
* **核心模块**：`clipboard_watch`、`notif_watch`、`folder_watch`、`scrcpy`、`send_to_phone`、`syncthing`、`syncthing_api`、`update_check`、`sunshine`、`shutdown`、`system_font`、`theme`、`theme_presets`、`spring`、`settings_spring`、`loading_shapes`、`runtime_env`。
* **数据目录**：默认 `%LOCALAPPDATA%\MD3Notify`（`md3_config.json`、`notify_history.json`、`system_font.log`、`startup_env.log`、`pixel_warm_soft.wav`）。
* **构建**：`cargo build --release`（默认 `winit + Skia` 渲染，Per-Monitor DPI v2 感知；可选 OpenGL 渲染：`cargo build --release --locked --no-default-features --features renderer-femtovg`，或软件渲染：`cargo build --release --locked --no-default-features --features renderer-software`）。
* **CI**：`build-rust.yml` 负责推送构建；`release-installer.yml` 负责打 `v*` 标签自动拉取最新官方 scrcpy 与 Syncthing，打包双安装包、静默安装冒烟测试并生成 `SHA256SUMS.txt`。
* **卸载**：Windows **设置 → 应用** 中卸载 `MD3 Notify (Rust)`（默认保留用户配置与历史）。

</details>

## License

MIT License。完整版内置的 scrcpy 与 Syncthing 遵循各自开源协议，完整第三方组件许可见 `THIRD_PARTY_NOTICES.md` 以及安装目录 `licenses/`、`scrcpy/` 内的许可文件。

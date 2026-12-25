use crate::shutdown::format_clock;
use crate::sunshine::ServiceState;
use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct AppTray {
    icon: TrayIcon,
    normal_icon: Icon,
    hidden_icon: Icon,
    scrcpy_hidden: bool,
    pub toggle_scrcpy: MenuItem,
    pub open_history: MenuItem,
    pub open_settings: MenuItem,
    pub open_config: MenuItem,
    /// `外部工具 ▸` 一级子菜单：统一收纳 Syncthing / Sunshine 及未来的第三方托管与联动工具
    pub _external_tools_menu: Submenu,
    /// 轻量 `Syncthing ▸` 子菜单（不重写 Syncthing 协议，只托管本地 syncthing.exe）
    pub _syncthing_menu: Submenu,
    pub syncthing_toggle: MenuItem,
    pub syncthing_console: MenuItem,
    /// 轻量 `Sunshine ▸` 子菜单（不内置 Sunshine 本体）；仅用于持有对象生命周期
    pub _sunshine_menu: Submenu,
    pub sunshine_status: MenuItem,
    pub sunshine_console: MenuItem,
    pub sunshine_start: MenuItem,
    pub sunshine_stop: MenuItem,
    pub sunshine_restart: MenuItem,
    /// `系统 ▸` 组：包含 `定时关机 ▸` 与退出
    pub _system_menu: Submenu,
    pub shutdown_menu: Submenu,
    pub shutdown_1m: MenuItem,
    pub shutdown_5m: MenuItem,
    pub shutdown_15m: MenuItem,
    pub shutdown_30m: MenuItem,
    pub shutdown_1h: MenuItem,
    pub shutdown_2h: MenuItem,
    pub shutdown_now: MenuItem,
    pub shutdown_cancel: MenuItem,
    pub quit: MenuItem,
}

fn load_ico_bytes(bytes: &[u8]) -> Option<Icon> {
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Icon::from_rgba(img.into_raw(), width, height).ok()
}

pub fn build_tray() -> Result<AppTray, Box<dyn std::error::Error>> {
    let normal_icon = load_ico_bytes(include_bytes!("../assets/app_icon.ico"))
        .ok_or("failed to decode app_icon.ico")?;
    let hidden_icon = load_ico_bytes(include_bytes!("../assets/app_icon_hidden.ico"))
        .ok_or("failed to decode app_icon_hidden.ico")?;
    let icon = normal_icon.clone();

    let menu = Menu::new();
    let toggle_scrcpy = MenuItem::new("显示 / 隐藏投屏", true, None);
    let open_history = MenuItem::new("通知历史（按需加载）", true, None);
    let open_settings = MenuItem::new("设置", true, None);
    let open_config = MenuItem::new("打开配置文件", true, None);
    let quit = MenuItem::new("退出", true, None);

    // Syncthing 子菜单：静默拉起/关闭本地现有 syncthing.exe，并打开 Web 控制台
    let syncthing_menu = Submenu::new("Syncthing", true);
    let syncthing_toggle = MenuItem::new("启动 / 停止 Syncthing", true, None);
    let syncthing_console = MenuItem::new("打开 Syncthing 控制台", true, None);
    syncthing_menu.append(&syncthing_toggle)?;
    syncthing_menu.append(&PredefinedMenuItem::separator())?;
    syncthing_menu.append(&syncthing_console)?;

    // 轻量 Sunshine 子菜单：仅提供 Web 控制台入口与按需提权的服务控制，不内置 Sunshine 本体
    let sunshine_menu = Submenu::new("Sunshine", true);
    let sunshine_status = MenuItem::new("Sunshine 服务：检测中…", false, None);
    let sunshine_console =
        MenuItem::new("打开 Web 控制台 (https://localhost:47990)", true, None);
    let sunshine_start = MenuItem::new("启动 Sunshine 服务", true, None);
    let sunshine_stop = MenuItem::new("停止 Sunshine 服务", true, None);
    let sunshine_restart = MenuItem::new("重启 Sunshine 服务", true, None);
    sunshine_menu.append(&sunshine_status)?;
    sunshine_menu.append(&PredefinedMenuItem::separator())?;
    sunshine_menu.append(&sunshine_console)?;
    sunshine_menu.append(&PredefinedMenuItem::separator())?;
    sunshine_menu.append(&sunshine_start)?;
    sunshine_menu.append(&sunshine_stop)?;
    sunshine_menu.append(&sunshine_restart)?;

    // 统一收进 `外部工具 ▸`，保持主菜单简洁；未来第三方工具也挂在该子菜单下
    let external_tools_menu = Submenu::new("外部工具", true);
    external_tools_menu.append(&syncthing_menu)?;
    external_tools_menu.append(&PredefinedMenuItem::separator())?;
    external_tools_menu.append(&sunshine_menu)?;

    // 系统组 → 定时关机子菜单
    let shutdown_menu = Submenu::new("定时关机", true);
    let shutdown_1m = MenuItem::new("1 分钟", true, None);
    let shutdown_5m = MenuItem::new("5 分钟", true, None);
    let shutdown_15m = MenuItem::new("15 分钟", true, None);
    let shutdown_30m = MenuItem::new("30 分钟", true, None);
    let shutdown_1h = MenuItem::new("1 小时", true, None);
    let shutdown_2h = MenuItem::new("2 小时", true, None);
    let shutdown_now = MenuItem::new("立即关机（需确认）", true, None);
    let shutdown_cancel = MenuItem::new("取消关机", true, None);
    shutdown_cancel.set_enabled(false);
    shutdown_menu.append(&shutdown_1m)?;
    shutdown_menu.append(&shutdown_5m)?;
    shutdown_menu.append(&shutdown_15m)?;
    shutdown_menu.append(&shutdown_30m)?;
    shutdown_menu.append(&shutdown_1h)?;
    shutdown_menu.append(&shutdown_2h)?;
    shutdown_menu.append(&PredefinedMenuItem::separator())?;
    shutdown_menu.append(&shutdown_now)?;
    shutdown_menu.append(&shutdown_cancel)?;

    let system_menu = Submenu::new("系统", true);
    system_menu.append(&shutdown_menu)?;
    system_menu.append(&PredefinedMenuItem::separator())?;
    system_menu.append(&quit)?;

    menu.append(&toggle_scrcpy)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&open_history)?;
    menu.append(&open_settings)?;
    menu.append(&open_config)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&external_tools_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&system_menu)?;

    let tray = TrayIconBuilder::new()
        .with_tooltip("MD3 Notify (Rust)")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        // 左键直接切换投屏；右键才弹出托盘菜单
        .with_menu_on_left_click(false)
        .build()?;

    Ok(AppTray {
        icon: tray,
        normal_icon,
        hidden_icon,
        scrcpy_hidden: false,
        toggle_scrcpy,
        open_history,
        open_settings,
        open_config,
        _external_tools_menu: external_tools_menu,
        _syncthing_menu: syncthing_menu,
        syncthing_toggle,
        syncthing_console,
        _sunshine_menu: sunshine_menu,
        sunshine_status,
        sunshine_console,
        sunshine_start,
        sunshine_stop,
        sunshine_restart,
        _system_menu: system_menu,
        shutdown_menu,
        shutdown_1m,
        shutdown_5m,
        shutdown_15m,
        shutdown_30m,
        shutdown_1h,
        shutdown_2h,
        shutdown_now,
        shutdown_cancel,
        quit,
    })
}

impl AppTray {
    /// scrcpy 隐藏态联动托盘图标：正常 `app_icon.ico`，隐藏态 `app_icon_hidden.ico`
    pub fn set_scrcpy_hidden(&mut self, hidden: bool) {
        if self.scrcpy_hidden == hidden {
            return;
        }
        let target = if hidden {
            self.hidden_icon.clone()
        } else {
            self.normal_icon.clone()
        };
        if self.icon.set_icon(Some(target)).is_ok() {
            self.scrcpy_hidden = hidden;
        }
    }

    /// 刷新 `Sunshine ▸` 菜单里的服务状态文字（运行中 / 已停止 …）
    pub fn set_sunshine_state(&self, state: ServiceState) {
        self.sunshine_status
            .set_text(format!("Sunshine 服务：{}", state.label()));
    }

    /// 同步 `系统` / `定时关机` 菜单标题的实时倒计时（None 表示无进行中的倒计时）
    pub fn set_shutdown_countdown(&self, remaining_secs: Option<u64>) {
        match remaining_secs {
            Some(secs) => {
                let clock = format_clock(secs);
                self.shutdown_menu
                    .set_text(format!("定时关机（剩余{clock}）"));
                self._system_menu
                    .set_text(format!("系统（关机倒计时{clock}）"));
                self.shutdown_cancel.set_enabled(true);
            }
            None => {
                self.shutdown_menu.set_text("定时关机");
                self._system_menu.set_text("系统");
                self.shutdown_cancel.set_enabled(false);
            }
        }
    }
}
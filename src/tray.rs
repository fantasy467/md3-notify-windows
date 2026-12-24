use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct AppTray {
    _icon: TrayIcon,
    pub toggle_scrcpy: MenuItem,
    pub open_history: MenuItem,
    pub open_config: MenuItem,
    /// 轻量 `Sunshine ▸` 子菜单（不内置 Sunshine 本体）；仅用于持有对象生命周期
    pub _sunshine_menu: Submenu,
    pub sunshine_console: MenuItem,
    pub sunshine_start: MenuItem,
    pub sunshine_stop: MenuItem,
    pub sunshine_restart: MenuItem,
    pub quit: MenuItem,
}

fn load_ico_bytes(bytes: &[u8]) -> Option<Icon> {
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Icon::from_rgba(img.into_raw(), width, height).ok()
}

pub fn build_tray() -> Result<AppTray, Box<dyn std::error::Error>> {
    let icon_bytes = include_bytes!("../assets/app_icon.ico");
    let icon = load_ico_bytes(icon_bytes).ok_or("failed to decode app_icon.ico")?;

    let menu = Menu::new();
    let toggle_scrcpy = MenuItem::new("显示 / 隐藏投屏", true, None);
    let open_history = MenuItem::new("通知历史（按需加载）", true, None);
    let open_config = MenuItem::new("打开配置文件", true, None);
    let quit = MenuItem::new("退出", true, None);

    // 轻量 Sunshine 子菜单：仅提供 Web 控制台入口与按需提权的服务控制，不内置 Sunshine 本体
    let sunshine_menu = Submenu::new("Sunshine", true);
    let sunshine_console =
        MenuItem::new("打开 Web 控制台 (https://localhost:47990)", true, None);
    let sunshine_start = MenuItem::new("启动 Sunshine 服务", true, None);
    let sunshine_stop = MenuItem::new("停止 Sunshine 服务", true, None);
    let sunshine_restart = MenuItem::new("重启 Sunshine 服务", true, None);
    sunshine_menu.append(&sunshine_console)?;
    sunshine_menu.append(&PredefinedMenuItem::separator())?;
    sunshine_menu.append(&sunshine_start)?;
    sunshine_menu.append(&sunshine_stop)?;
    sunshine_menu.append(&sunshine_restart)?;

    menu.append(&toggle_scrcpy)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&open_history)?;
    menu.append(&open_config)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&sunshine_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&quit)?;

    let tray = TrayIconBuilder::new()
        .with_tooltip("MD3 Notify (Rust)")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .build()?;

    Ok(AppTray {
        _icon: tray,
        toggle_scrcpy,
        open_history,
        open_config,
        _sunshine_menu: sunshine_menu,
        sunshine_console,
        sunshine_start,
        sunshine_stop,
        sunshine_restart,
        quit,
    })
}
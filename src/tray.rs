use crate::shutdown::format_clock;
use crate::sunshine::ServiceState;
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct AppTray {
    icon: TrayIcon,
    normal_icon: Icon,
    hidden_icon: Icon,
    scrcpy_hidden: bool,
    /// `投屏 ▸` 组
    pub _scrcpy_menu: Submenu,
    pub toggle_scrcpy: MenuItem,
    pub restart_scrcpy: MenuItem,
    pub open_history: MenuItem,
    pub clear_history: MenuItem,
    pub open_settings: MenuItem,
    pub autostart: CheckMenuItem,
    pub open_base_dir: MenuItem,
    pub open_config: MenuItem,
    pub restart_app: MenuItem,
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
    /// `系统 ▸` 组：开机自启 / 打开目录 / 打开配置文件 / 重启程序 / 清空通知历史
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
    let restart_scrcpy = MenuItem::new("重新启动投屏", true, None);
    let open_history = MenuItem::new("通知历史", true, None);
    let clear_history = MenuItem::new("清空通知历史", true, None);
    let open_settings = MenuItem::new("设置", true, None);
    let autostart = CheckMenuItem::new("开机自启", true, autostart_enabled(), None);
    let open_base_dir = MenuItem::new("打开安装/配置目录", true, None);
    let open_config = MenuItem::new("打开配置文件", true, None);
    let restart_app = MenuItem::new("重启程序", true, None);
    let quit = MenuItem::new("退出", true, None);

    let scrcpy_menu = Submenu::new("投屏", true);
    scrcpy_menu.append(&toggle_scrcpy)?;
    scrcpy_menu.append(&restart_scrcpy)?;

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

    // 系统组：开机自启 / 打开目录 / 打开配置文件 / 重启程序 / 清空通知历史
    let system_menu = Submenu::new("系统", true);
    system_menu.append(&autostart)?;
    system_menu.append(&PredefinedMenuItem::separator())?;
    system_menu.append(&open_base_dir)?;
    system_menu.append(&open_config)?;
    system_menu.append(&restart_app)?;
    system_menu.append(&PredefinedMenuItem::separator())?;
    system_menu.append(&clear_history)?;

    // 右键根菜单：高频「通知历史」「设置」「退出」一级直达，其余按功能收进子菜单并用分隔线区分
    menu.append(&open_history)?;
    menu.append(&open_settings)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&scrcpy_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&external_tools_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&shutdown_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&system_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&quit)?;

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
        _scrcpy_menu: scrcpy_menu,
        toggle_scrcpy,
        restart_scrcpy,
        open_history,
        clear_history,
        open_settings,
        autostart,
        open_base_dir,
        open_config,
        restart_app,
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



/// 读取 HKCU\Software\Microsoft\Windows\CurrentVersion\Run 中本程序的开机自启状态
#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

    let mut size = 0u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            w!("MD3Notify"),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if res != ERROR_SUCCESS || size <= 2 {
        return false;
    }
    let mut buf = vec![0u16; (size as usize + 1) / 2];
    let mut data_size = (buf.len() * std::mem::size_of::<u16>()) as u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            w!("MD3Notify"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut data_size),
        )
    };
    if res != ERROR_SUCCESS {
        return false;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let raw = String::from_utf16_lossy(&buf[..len]);
    let reg_path = raw.trim().trim_matches('"').trim();
    let Ok(current) = std::env::current_exe() else {
        return false;
    };
    let current_path = current.to_string_lossy();
    let current_path = current_path.trim().trim_matches('"').trim();
    !reg_path.is_empty() && reg_path.to_lowercase() == current_path.to_lowercase()
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    false
}

/// 写入/删除 HKCU\Software\Microsoft\Windows\CurrentVersion\Run 中本程序开机自启项
#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    let mut hkey = HKEY::default();
    let open_res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            None,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if open_res != ERROR_SUCCESS {
        return Err(format!("打开注册表 Run 项失败（错误码 {}）", open_res.0));
    }
    let result = if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败：{e}"))?;
        let cmd = format!("\"{}\"", exe.display());
        let mut wide: Vec<u16> = cmd.encode_utf16().collect();
        wide.push(0);
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * std::mem::size_of::<u16>())
        };
        let res = unsafe {
            RegSetValueExW(hkey, w!("MD3Notify"), None, REG_SZ, Some(bytes))
        };
        if res == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("写入开机自启失败（错误码 {}）", res.0))
        }
    } else {
        let res = unsafe { RegDeleteValueW(hkey, w!("MD3Notify")) };
        if res == ERROR_SUCCESS || res.0 == 2 {
            Ok(())
        } else {
            Err(format!("删除开机自启项失败（错误码 {}）", res.0))
        }
    };
    let _ = unsafe { RegCloseKey(hkey) };
    result
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Err("仅支持 Windows".to_string())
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
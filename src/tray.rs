use crate::config::AppConfig;
use crate::scrcpy::{AdbDevice, TrayMirrorState};
use crate::shutdown::format_clock;
use crate::sunshine::ServiceState;
use tray_icon::menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct AppTray {
    icon: TrayIcon,
    normal_icon: Icon,
    active_icon: Icon,
    hidden_icon: Icon,
    scrcpy_state: TrayMirrorState,
    /// 投屏组（一级平铺）：打开手机投屏 / 投屏指定设备 ▸ / 连接时自动投屏
    pub toggle_scrcpy: MenuItem,
    pub _device_menu: Submenu,
    device_placeholder: Option<MenuItem>,
    device_items: Vec<MenuItem>,
    pub auto_open_scrcpy: CheckMenuItem,
    /// 通知 ▸ 子菜单：统一管理查看通知记录 / 开关 / 测试卡片 / 测试发送文件动画
    pub open_history: MenuItem,
    pub _notify_menu: Submenu,
    pub pause_clipboard: CheckMenuItem,
    pub pause_other: CheckMenuItem,
    pub mute_sound: CheckMenuItem,
    pub test_notif: MenuItem,
    pub test_send_anim: MenuItem,
    /// 下半部分：设置... / 外部工具 ▸ / 定时关机 ▸ / 系统 ▸ / 退出
    pub open_settings: MenuItem,
    pub clear_history: MenuItem,
    pub autostart: CheckMenuItem,
    pub open_base_dir: MenuItem,
    pub open_config: MenuItem,
    pub restart_app: MenuItem,
    pub _external_tools_menu: Submenu,
    pub _syncthing_menu: Submenu,
    pub syncthing_toggle: MenuItem,
    pub syncthing_console: MenuItem,
    pub _sunshine_menu: Submenu,
    pub sunshine_status: MenuItem,
    pub sunshine_console: MenuItem,
    pub sunshine_start: MenuItem,
    pub sunshine_stop: MenuItem,
    pub sunshine_restart: MenuItem,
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

/// 读取 Windows 托盘小图标目标像素尺寸。
/// 基线取 32px：即使托盘在进程尚未 DPI 感知时创建，系统把 32px 缩小到 16/20/24px 也清晰；
/// 高 DPI（250%+）SM_CXSMICON>32 时再取更大的 48/64 帧，避免 16px 小图被放大发糊。
fn tray_target_icon_px() -> u32 {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
        (GetSystemMetrics(SM_CXSMICON).max(32) as u32).min(256)
    }
    #[cfg(not(windows))]
    {
        32
    }
}

/// 从多尺寸 ICO 中精准抽取与托盘目标尺寸最接近的 PNG 帧，避免拿 256px 大图让系统缩放发糊。
fn load_ico_tray_icon(bytes: &[u8]) -> Option<Icon> {
    if bytes.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if bytes.len() < 6 + count * 16 {
        return None;
    }
    let target = tray_target_icon_px();
    let mut best: Option<(u32, usize, usize)> = None;
    for i in 0..count {
        let base = 6 + i * 16;
        let w = if bytes[base] == 0 { 256u32 } else { bytes[base] as u32 };
        let size = u32::from_le_bytes([bytes[base + 8], bytes[base + 9], bytes[base + 10], bytes[base + 11]]) as usize;
        let off = u32::from_le_bytes([bytes[base + 12], bytes[base + 13], bytes[base + 14], bytes[base + 15]]) as usize;
        if off.checked_add(size).map(|end| end > bytes.len()).unwrap_or(true) || size < 8 {
            continue;
        }
        // 优先精确匹配目标尺寸，其次选比目标略大的最小尺寸，最后回退最大可用尺寸
        let score = if w == target { 0u32 } else if w > target { 1000 + (w - target) } else { 10000 + (target - w) };
        if best.map(|(b, _, _)| score < b).unwrap_or(true) {
            best = Some((score, off, size));
        }
    }
    let (_, off, size) = best?;
    let frame = bytes.get(off..off + size)?;
    let img = image::load_from_memory(frame).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Icon::from_rgba(img.into_raw(), width, height).ok()
}

pub fn build_tray(cfg: &AppConfig) -> Result<AppTray, Box<dyn std::error::Error>> {
    let normal_icon = load_ico_tray_icon(include_bytes!("../assets/app_icon.ico"))
        .ok_or("failed to decode app_icon.ico")?;
    let active_icon = load_ico_tray_icon(include_bytes!("../assets/app_icon_active.ico"))
        .ok_or("failed to decode app_icon_active.ico")?;
    let hidden_icon = load_ico_tray_icon(include_bytes!("../assets/app_icon_hidden.ico"))
        .ok_or("failed to decode app_icon_hidden.ico")?;
    let icon = normal_icon.clone();

    let menu = Menu::new();

    // ── 投屏组（一级平铺，不再包进「投屏 ▸」子菜单）──────────────────────
    let toggle_scrcpy = MenuItem::new("打开手机投屏", true, None);
    let device_menu = Submenu::new("投屏指定设备", true);
    let device_placeholder = MenuItem::new("未检测到设备", false, None);
    device_menu.append(&device_placeholder)?;
    let auto_open_scrcpy =
        CheckMenuItem::new("连接时自动投屏", true, cfg.auto_open_scrcpy, None);

    // ── 通知 ▸ 子菜单（所有通知相关项目统一收进这里）───────────────────
    let open_history = MenuItem::new("查看通知记录", true, None);
    let notify_menu = Submenu::new("通知", true);
    let pause_clipboard = CheckMenuItem::new(
        "暂停剪贴板通知",
        true,
        cfg.pause_clipboard_notifications,
        None,
    );
    let pause_other = CheckMenuItem::new(
        "暂停其它应用通知",
        true,
        cfg.pause_other_notifications,
        None,
    );
    let mute_sound =
        CheckMenuItem::new("静音提示音", true, cfg.mute_notification_sounds, None);
    let test_notif = MenuItem::new("测试其它通知", true, None);
    let test_send_anim = MenuItem::new("测试发送文件动画", true, None);
    let clear_history = MenuItem::new("清空通知历史", true, None);
    notify_menu.append(&open_history)?;
    notify_menu.append(&clear_history)?;
    notify_menu.append(&PredefinedMenuItem::separator())?;
    notify_menu.append(&pause_clipboard)?;
    notify_menu.append(&pause_other)?;
    notify_menu.append(&mute_sound)?;
    notify_menu.append(&PredefinedMenuItem::separator())?;
    notify_menu.append(&test_notif)?;
    notify_menu.append(&test_send_anim)?;

    // ── 下半部分 ───────────────────────────────────────────────────────
    let open_settings = MenuItem::new("设置...", true, None);
    let autostart = CheckMenuItem::new("开机自启", true, autostart_enabled(), None);
    let open_base_dir = MenuItem::new("打开安装/配置目录", true, None);
    let open_config = MenuItem::new("打开配置文件", true, None);
    let restart_app = MenuItem::new("重启程序", true, None);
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
    let sunshine_status = MenuItem::new("状态：检测中…", false, None);
    let sunshine_console = MenuItem::new("打开 Web 控制台", true, None);
    let sunshine_start = MenuItem::new("启动服务", true, None);
    let sunshine_stop = MenuItem::new("停止服务", true, None);
    let sunshine_restart = MenuItem::new("重启服务", true, None);
    sunshine_menu.append(&sunshine_status)?;
    sunshine_menu.append(&PredefinedMenuItem::separator())?;
    sunshine_menu.append(&sunshine_console)?;
    sunshine_menu.append(&PredefinedMenuItem::separator())?;
    sunshine_menu.append(&sunshine_start)?;
    sunshine_menu.append(&sunshine_stop)?;
    sunshine_menu.append(&sunshine_restart)?;

    // 统一收进 `外部工具 ▸`
    let external_tools_menu = Submenu::new("外部工具", true);
    external_tools_menu.append(&syncthing_menu)?;
    external_tools_menu.append(&PredefinedMenuItem::separator())?;
    external_tools_menu.append(&sunshine_menu)?;

    // 定时关机子菜单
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

    // 系统组：开机自启 / 打开目录 / 打开配置文件 / 重启程序
    let system_menu = Submenu::new("系统", true);
    system_menu.append(&autostart)?;
    system_menu.append(&PredefinedMenuItem::separator())?;
    system_menu.append(&open_base_dir)?;
    system_menu.append(&open_config)?;
    system_menu.append(&restart_app)?;

    // 根菜单顺序：投屏组 → 通知 ▸ → 设置... → 外部工具 ▸ → 定时关机 ▸ → 系统 ▸ → 退出
    menu.append(&toggle_scrcpy)?;
    menu.append(&device_menu)?;
    menu.append(&auto_open_scrcpy)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&notify_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&open_settings)?;
    menu.append(&external_tools_menu)?;
    menu.append(&shutdown_menu)?;
    menu.append(&system_menu)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&quit)?;

    let tray = TrayIconBuilder::new()
        .with_tooltip(concat!("MD3 Notify (Rust) v", env!("CARGO_PKG_VERSION")))
        .with_icon(icon)
        .with_menu(Box::new(menu))
        // 左键直接切换投屏；右键才弹出托盘菜单
        .with_menu_on_left_click(false)
        .build()?;

    Ok(AppTray {
        icon: tray,
        normal_icon,
        active_icon,
        hidden_icon,
        scrcpy_state: TrayMirrorState::Inactive,
        toggle_scrcpy,
        _device_menu: device_menu,
        device_placeholder: Some(device_placeholder),
        device_items: Vec::new(),
        auto_open_scrcpy,
        open_history,
        _notify_menu: notify_menu,
        pause_clipboard,
        pause_other,
        mute_sound,
        test_notif,
        test_send_anim,
        open_settings,
        clear_history,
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
    /// 投屏三态联动托盘图标：
    /// - 未投屏：蓝色 `app_icon.ico`
    /// - 投屏中且窗口可见：黄色 `app_icon_active.ico`
    /// - 投屏中且已隐藏：红色 `app_icon_hidden.ico`
    pub fn set_scrcpy_state(&mut self, state: TrayMirrorState) {
        if self.scrcpy_state == state {
            return;
        }
        let target = match state {
            TrayMirrorState::Inactive => self.normal_icon.clone(),
            TrayMirrorState::Active => self.active_icon.clone(),
            TrayMirrorState::Hidden => self.hidden_icon.clone(),
        };
        if self.icon.set_icon(Some(target)).is_ok() {
            self.scrcpy_state = state;
        }
    }

    /// 动态重建 `投屏指定设备 ▸` 子菜单：无设备时显示禁用占位项「未检测到设备」
    pub fn set_adb_devices(&mut self, devices: &[AdbDevice]) {
        for item in self.device_items.drain(..) {
            let _ = self._device_menu.remove(&item);
        }
        if let Some(placeholder) = self.device_placeholder.take() {
            let _ = self._device_menu.remove(&placeholder);
        }
        if devices.is_empty() {
            let placeholder = MenuItem::new("未检测到设备", false, None);
            let _ = self._device_menu.append(&placeholder);
            self.device_placeholder = Some(placeholder);
            return;
        }
        for dev in devices {
            let id = MenuId::new(format!("scrcpy-device:{}", dev.serial));
            let item = MenuItem::with_id(id, dev.display_label(), true, None);
            if self._device_menu.append(&item).is_ok() {
                self.device_items.push(item);
            }
        }
    }

    /// 配置变更后同步菜单勾选状态（设置页应用 / 托盘通知开关）
    pub fn sync_from_config(&self, cfg: &AppConfig) {
        self.auto_open_scrcpy.set_checked(cfg.auto_open_scrcpy);
        self.pause_clipboard
            .set_checked(cfg.pause_clipboard_notifications);
        self.pause_other.set_checked(cfg.pause_other_notifications);
        self.mute_sound.set_checked(cfg.mute_notification_sounds);
    }

    /// 刷新 `Sunshine ▸` 菜单里的服务状态文字（运行中 / 已停止 …）
    pub fn set_sunshine_state(&self, state: ServiceState) {
        self.sunshine_status
            .set_text(format!("状态：{}", state.label()));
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
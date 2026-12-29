//! MD3E 主题系统：
//! - 系统界面字体由 `crate::system_font` 在启动时解析一次并缓存，注入 `Theme.font-family` 与
//!   `Theme.font-weight-floor`；默认关闭时保持 Slint 原始默认字体与字重。
//! - 全局主题预设由 `crate::theme_presets` 提供（默认 cloud_blue 云海蓝，共13套）；
//!   `ThemeMode` 支持 system / light / dark，`ThemePreset` 持久化在 md3_config.json；
//!   点击设置页选项后调用 `set_preferences` 并立即通过 `snapshot()` 全局热更新所有窗口。
//! - 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`
//!   （0 = Dark，1 = Light，失败默认 Light）决定 system 模式的深浅色。
//! - 检测软件渲染路径（`SLINT_BACKEND` 含 software / RDP 远程会话）并关闭 `Theme.enable-shadows`。
//! - 通过 DWM `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND` 为 history / settings 独立窗口
//!   应用 Win11 原生圆角，不在 Slint 根布局画假透明留白。

use crate::theme_presets::{self, ThemePalette};
use slint::ComponentHandle;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ThemePrefs {
    mode: &'static str,
    preset: &'static str,
}

static THEME_PREFS: Mutex<Option<ThemePrefs>> = Mutex::new(None);
static THEME_DIRTY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeSnapshot {
    pub font_family: String,
    /// 系统字体解析成功且字重大于 400 时的普通文本字重下限；默认 400（保持原 token 不变）
    pub font_weight_floor: i32,
    pub dark: bool,
    pub enable_shadows: bool,
    pub palette: ThemePalette,
}

impl Default for ThemeSnapshot {
    fn default() -> Self {
        Self {
            font_family: String::new(),
            font_weight_floor: 400,
            dark: false,
            enable_shadows: true,
            palette: theme_presets::resolve_palette(theme_presets::DEFAULT_PRESET_ID, false),
        }
    }
}

/// 启动时从 AppConfig 初始化主题偏好缓存（在任何窗口创建之前调用一次）。
pub fn initialize(mode: &str, preset: &str) {
    let prefs = ThemePrefs {
        mode: theme_presets::normalize_theme_mode(mode),
        preset: theme_presets::normalize_preset_id(preset),
    };
    *THEME_PREFS.lock().unwrap_or_else(|e| e.into_inner()) = Some(prefs);
    THEME_DIRTY.store(false, Ordering::SeqCst);
}

/// 设置页点击切换深浅模式或主题色后更新缓存；主循环在下一 tick（≤250ms）自动热更新全部窗口。
pub fn set_preferences(mode: &str, preset: &str) {
    let prefs = ThemePrefs {
        mode: theme_presets::normalize_theme_mode(mode),
        preset: theme_presets::normalize_preset_id(preset),
    };
    *THEME_PREFS.lock().unwrap_or_else(|e| e.into_inner()) = Some(prefs);
    THEME_DIRTY.store(true, Ordering::SeqCst);
}

/// 主循环消费一次“设置页刚修改主题”的脏标记，确保无需等 2 秒轮询即可立即生效。
pub fn take_dirty() -> bool {
    THEME_DIRTY.swap(false, Ordering::SeqCst)
}

fn current_prefs() -> ThemePrefs {
    THEME_PREFS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or(ThemePrefs {
            mode: theme_presets::DEFAULT_THEME_MODE,
            preset: theme_presets::DEFAULT_PRESET_ID,
        })
}

pub fn apps_light_value_to_dark(value: u32) -> bool {
    // 0 = Dark, 1 = Light；其它异常值按 Light 处理
    value == 0
}

#[cfg(windows)]
fn read_apps_use_light_theme() -> Option<u32> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if res == ERROR_SUCCESS {
        Some(value)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn read_apps_use_light_theme() -> Option<u32> {
    None
}

#[cfg(windows)]
fn software_rendering_session() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

#[cfg(not(windows))]
fn software_rendering_session() -> bool {
    false
}

/// 检测软件渲染路径：
/// - `SLINT_BACKEND` 显式包含 `software` / `sw`（如 `winit-software`）；
/// - Windows 远程桌面会话（无硬件加速）。
pub fn is_software_rendering() -> bool {
    if let Ok(backend) = std::env::var("SLINT_BACKEND") {
        let b = backend.to_ascii_lowercase();
        if b.contains("software") || b.contains("-sw") || b == "sw" {
            return true;
        }
    }
    if let Ok(session) = std::env::var("SESSIONNAME") {
        if session.to_ascii_uppercase().starts_with("RDP") {
            return true;
        }
    }
    software_rendering_session()
}

pub fn snapshot() -> ThemeSnapshot {
    // 启动时解析一次并缓存的系统字体结果；未开启或解析失败时为空字符串（保持 Slint 默认字体）
    let font_family = crate::system_font::font_family();
    let font_weight_floor = crate::system_font::font_weight_floor();
    let prefs = current_prefs();
    let system_dark = read_apps_use_light_theme()
        .map(apps_light_value_to_dark)
        .unwrap_or(false);
    let dark = match prefs.mode {
        "light" => false,
        "dark" => true,
        _ => system_dark,
    };
    let enable_shadows = !is_software_rendering();
    let palette = theme_presets::resolve_palette(prefs.preset, dark);
    ThemeSnapshot {
        font_family,
        font_weight_floor,
        dark,
        enable_shadows,
        palette,
    }
}

fn rgb_color(c: [u8; 3]) -> slint::Color {
    slint::Color::from_rgb_u8(c[0], c[1], c[2])
}

macro_rules! inject_theme {
    ($global:expr, $snap:expr) => {{
        let g = $global;
        let p = &$snap.palette;
        g.set_font_family($snap.font_family.as_str().into());
        g.set_font_weight_floor($snap.font_weight_floor);
        g.set_dark($snap.dark);
        g.set_enable_shadows($snap.enable_shadows);
        g.set_keyboard_focus_mode(false);
        g.set_primary(rgb_color(p.primary));
        g.set_on_primary(rgb_color(p.on_primary));
        g.set_primary_container(rgb_color(p.primary_container));
        g.set_on_primary_container(rgb_color(p.on_primary_container));
        g.set_secondary(rgb_color(p.secondary));
        g.set_on_secondary(rgb_color(p.on_secondary));
        g.set_secondary_container(rgb_color(p.secondary_container));
        g.set_on_secondary_container(rgb_color(p.on_secondary_container));
        g.set_tertiary(rgb_color(p.tertiary));
        g.set_on_tertiary(rgb_color(p.on_tertiary));
        g.set_tertiary_container(rgb_color(p.tertiary_container));
        g.set_on_tertiary_container(rgb_color(p.on_tertiary_container));
        g.set_error(rgb_color(p.error));
        g.set_on_error(rgb_color(p.on_error));
        g.set_error_container(rgb_color(p.error_container));
        g.set_on_error_container(rgb_color(p.on_error_container));
        g.set_surface(rgb_color(p.surface));
        g.set_surface_container_lowest(rgb_color(p.surface_container_lowest));
        g.set_surface_container_low(rgb_color(p.surface_container_low));
        g.set_surface_container(rgb_color(p.surface_container));
        g.set_surface_container_high(rgb_color(p.surface_container_high));
        g.set_surface_container_highest(rgb_color(p.surface_container_highest));
        g.set_page_bg(rgb_color(p.page_bg));
        g.set_card_bg(rgb_color(p.card_bg));
        g.set_floating_bg(rgb_color(p.floating_bg));
        g.set_toolbar_bg(rgb_color(p.toolbar_bg));
        g.set_field_bg(rgb_color(p.field_bg));
        g.set_on_surface(rgb_color(p.on_surface));
        g.set_on_surface_variant(rgb_color(p.on_surface_variant));
        g.set_outline(rgb_color(p.outline));
        g.set_outline_variant(rgb_color(p.outline_variant));
    }};
}

pub fn apply_to_toast(win: &crate::toast_ui::ToastStackWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::toast_ui::Theme>(), snap);
}

pub fn apply_to_history(win: &crate::history_ui::HistoryWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::history_ui::Theme>(), snap);
}

pub fn apply_to_settings(win: &crate::settings_ui::SettingsWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::settings_ui::Theme>(), snap);
}

pub fn apply_to_editor(win: &crate::editor_ui::EditorWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::editor_ui::Theme>(), snap);
}

pub fn apply_to_reply(win: &crate::reply_ui::ReplyWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::reply_ui::Theme>(), snap);
}

pub fn apply_to_pill(win: &crate::shutdown_pill_ui::ShutdownPillWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::shutdown_pill_ui::Theme>(), snap);
}

/// 为独立窗口（history / settings）启用 Win11 DWM 原生圆角 `DWMWCP_ROUND`。
/// 需要在窗口 `show()` 之后调用（此时原生 HWND 已创建）。
#[cfg(windows)]
pub fn apply_dwm_round_corners<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };

    let window_handle = handle.window().window_handle();
    let Ok(raw) = window_handle.window_handle() else {
        return false;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win) => {
            let hwnd = HWND(win.hwnd.get() as *mut core::ffi::c_void);
            let pref = DWMWCP_ROUND;
            unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<windows::Win32::Graphics::Dwm::DWM_WINDOW_CORNER_PREFERENCE>() as u32,
                )
                .is_ok()
            }
        }
        _ => false,
    }
}

#[cfg(not(windows))]
pub fn apply_dwm_round_corners<H: ComponentHandle>(_handle: &H) -> bool {
    false
}

/// 统一把独立窗口（settings / history / editor）带到最前台：
/// - 先清除 Slint/winit 的 minimized 标记，再对原生 HWND 做 SW_RESTORE / SW_SHOW；
/// - 瞬态 HWND_TOPMOST → HWND_NOTOPMOST 且带 SWP_SHOWWINDOW；
/// - 规范方向 AttachThreadInput(our, foreground) + 轻点 Alt 解除前台锁定 + BringWindowToTop +
///   SwitchToThisWindow + SetForegroundWindow，确保从托盘/无焦点 Toast 触发也能真正弹到前台并聚焦。
#[cfg(windows)]
pub fn bring_window_to_front<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        KEYEVENTF_KEYUP, SetActiveWindow, SetFocus, VK_MENU, keybd_event,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, HWND_NOTOPMOST,
        HWND_TOPMOST, IsIconic, IsWindowVisible, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
        ShowWindow, ShowWindowAsync, SwitchToThisWindow,
    };

    // 先清除 Slint/winit 内部的最小化状态，否则后续 show() 可能仍保持 minimized
    handle.window().set_minimized(false);
    handle.window().request_redraw();
    let window_handle = handle.window().window_handle();
    let Ok(raw) = window_handle.window_handle() else {
        return false;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win) => {
            let hwnd = HWND(win.hwnd.get() as *mut core::ffi::c_void);
            unsafe {
                let visible = IsWindowVisible(hwnd).as_bool();
                if IsIconic(hwnd).as_bool() || !visible {
                    let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_NOTOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );

                let foreground = GetForegroundWindow();
                let fg_thread = if foreground.0.is_null() {
                    0
                } else {
                    GetWindowThreadProcessId(foreground, None)
                };
                let our_thread = GetCurrentThreadId();
                let mut attached_fwd = false;
                let mut attached_back = false;
                if fg_thread != 0 && fg_thread != our_thread {
                    attached_fwd = AttachThreadInput(our_thread, fg_thread, true).as_bool();
                    attached_back = AttachThreadInput(fg_thread, our_thread, true).as_bool();
                }
                // 轻敲一次 Alt（按下+抬起）解除 Windows 前台锁定（不产生字符输入）
                keybd_event(VK_MENU.0 as u8, 0, Default::default(), 0);
                keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
                SwitchToThisWindow(hwnd, true);
                let _ = SetActiveWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
                if attached_fwd || attached_back {
                    if attached_back {
                        let _ = AttachThreadInput(fg_thread, our_thread, false);
                    }
                    if attached_fwd {
                        let _ = AttachThreadInput(our_thread, fg_thread, false);
                    }
                }
            }
            true
        }
        _ => false,
    }
}

#[cfg(not(windows))]
pub fn bring_window_to_front<H: ComponentHandle>(_handle: &H) -> bool {
    false
}

static TOAST_HIT_RECTS: std::sync::Mutex<Vec<(i32, i32, i32, i32)>> =
    std::sync::Mutex::new(Vec::new());

/// 更新 ToastStackWindow 卡片命中矩形（物理像素）；窗口透明空白区域将返回 HTTRANSPARENT 穿透点击。
pub fn set_toast_hit_regions(rects: Vec<(i32, i32, i32, i32)>) {
    if let Ok(mut guard) = TOAST_HIT_RECTS.lock() {
        *guard = rects;
    }
}

#[cfg(windows)]
unsafe extern "system" fn toast_hit_subclass_proc(
    hwnd: windows::Win32::Foundation::HWND,
    umsg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _uidsubclass: usize,
    _dwrefdata: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::Shell::DefSubclassProc;
    use windows::Win32::UI::WindowsAndMessaging::{HTTRANSPARENT, WM_NCHITTEST};

    if umsg == WM_NCHITTEST {
        let x = (lparam.0 & 0xffff) as u16 as i16 as i32;
        let y = ((lparam.0 >> 16) & 0xffff) as u16 as i16 as i32;
        let inside = TOAST_HIT_RECTS
            .lock()
            .map(|rects| {
                rects
                    .iter()
                    .any(|(l, t, r, b)| x >= *l && x <= *r && y >= *t && y <= *b)
            })
            .unwrap_or(true);
        if !inside {
            return LRESULT(HTTRANSPARENT as isize);
        }
    }
    unsafe { DefSubclassProc(hwnd, umsg, wparam, lparam) }
}

/// 给 ToastStackWindow 安装子类化命中测试：卡片及阴影区域正常交互，其余透明区点击穿透到桌面/下层窗口。
#[cfg(windows)]
pub fn install_pass_through_hit_test<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::SetWindowSubclass;

    let window_handle = handle.window().window_handle();
    let Ok(raw) = window_handle.window_handle() else {
        return false;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win) => {
            let hwnd = HWND(win.hwnd.get() as *mut core::ffi::c_void);
            unsafe { SetWindowSubclass(hwnd, Some(toast_hit_subclass_proc), 0x4D33, 0).as_bool() }
        }
        _ => false,
    }
}

#[cfg(not(windows))]
pub fn install_pass_through_hit_test<H: ComponentHandle>(_handle: &H) -> bool {
    false
}

/// 为设置 / 历史等普通窗口显式设置与可执行文件资源（build.rs 嵌入的 `assets/app_icon.ico`，资源 ID 1）
/// 一致的大/小窗口图标，确保任务栏按钮与 Alt+Tab 显示蓝色铃铛图标。
/// 图标句柄按 (大图标尺寸, 小图标尺寸) 缓存，进程生命周期只加载一次，避免每次开窗
/// 重复 LoadImageW 造成 USER/GDI 句柄泄漏与冷启动抖动。
#[cfg(windows)]
pub fn apply_default_window_icon<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::collections::HashMap;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{HINSTANCE, HMODULE, HWND};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GCLP_HICON, GCLP_HICONSM, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON,
        LR_DEFAULTCOLOR, LR_DEFAULTSIZE, LR_LOADFROMFILE, LoadIconW, LoadImageW, SM_CXICON,
        SM_CXSMICON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetClassLongPtrW, SetWindowPos,
    };
    use windows::core::PCWSTR;

    type IconCache = HashMap<(i32, i32), (isize, Option<isize>)>;
    static ICON_CACHE: OnceLock<Mutex<IconCache>> = OnceLock::new();

    #[derive(Clone, Copy)]
    struct LoadedIcons {
        big: isize,
        small: Option<isize>,
    }

    fn apply_icons(hwnd: HWND, icons: LoadedIcons) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETICON};
        unsafe {
            if icons.big != 0 {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(icons.big)),
                );
                let _ = SetClassLongPtrW(hwnd, GCLP_HICON, icons.big);
            }
            if let Some(small) = icons.small {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(small)),
                );
                let _ = SetClassLongPtrW(hwnd, GCLP_HICONSM, small);
            }
            // 强制刷新非客户区标题栏图标（不移动、不改大小、不抢焦点）
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn load_icons(module: HMODULE, big_w: i32, small_w: i32) -> Option<LoadedIcons> {
        let hinst = HINSTANCE(module.0);
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()));
        let mut icon_files: Vec<std::path::PathBuf> = Vec::new();
        if let Some(dir) = exe_dir.as_ref() {
            icon_files.push(dir.join("app_icon.ico"));
            icon_files.push(dir.join("assets").join("app_icon.ico"));
        }
        let load_from_file = |cx: i32, cy: i32| -> Option<HICON> {
            for file in &icon_files {
                if !file.is_file() {
                    continue;
                }
                let wide: Vec<u16> = file
                    .as_os_str()
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                unsafe {
                    if let Ok(handle) = LoadImageW(
                        None,
                        PCWSTR(wide.as_ptr()),
                        IMAGE_ICON,
                        cx,
                        cy,
                        LR_LOADFROMFILE | LR_DEFAULTCOLOR,
                    ) {
                        if !handle.0.is_null() {
                            return Some(HICON(handle.0));
                        }
                    }
                }
            }
            None
        };
        let load_at = |cx: i32, cy: i32| -> Option<HICON> {
            unsafe {
                // 1. EXE 嵌入资源（build.rs 资源 ID 1）按目标尺寸加载；0 句柄视为失败
                if let Ok(handle) = LoadImageW(
                    Some(hinst),
                    PCWSTR(1 as *const u16),
                    IMAGE_ICON,
                    cx,
                    cy,
                    LR_DEFAULTCOLOR,
                ) {
                    if !handle.0.is_null() {
                        return Some(HICON(handle.0));
                    }
                }
                // 2. 回退程序目录同目录 / assets 下的 app_icon.ico（按目标尺寸加载）
                if let Some(icon) = load_from_file(cx, cy) {
                    return Some(icon);
                }
                // 3. 再回退默认尺寸文件图标与内嵌图标资源
                for file in &icon_files {
                    if file.is_file() {
                        let wide: Vec<u16> = file
                            .as_os_str()
                            .encode_wide()
                            .chain(std::iter::once(0))
                            .collect();
                        if let Ok(handle) = LoadImageW(
                            None,
                            PCWSTR(wide.as_ptr()),
                            IMAGE_ICON,
                            0,
                            0,
                            LR_LOADFROMFILE | LR_DEFAULTSIZE | LR_DEFAULTCOLOR,
                        ) {
                            if !handle.0.is_null() {
                                return Some(HICON(handle.0));
                            }
                        }
                    }
                }
                LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).ok()
            }
        };
        let big = load_at(big_w, big_w)?;
        let small = load_at(small_w, small_w).or_else(|| Some(big));
        Some(LoadedIcons {
            big: big.0 as isize,
            small: small.map(|icon| icon.0 as isize),
        })
    }

    let window_handle = handle.window().window_handle();
    let Ok(raw) = window_handle.window_handle() else {
        return false;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win) => {
            let hwnd = HWND(win.hwnd.get() as *mut core::ffi::c_void);
            let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
                return false;
            };
            let big_w = unsafe { GetSystemMetrics(SM_CXICON) }.max(32);
            let small_w = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
            let key = (big_w, small_w);
            if let Some(icons) = ICON_CACHE
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .ok()
                .and_then(|cache| cache.get(&key).copied())
                .map(|(big, small)| LoadedIcons { big, small })
            {
                apply_icons(hwnd, icons);
                return true;
            }
            let Some(icons) = load_icons(module, big_w, small_w) else {
                return false;
            };
            if let Ok(mut cache) = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
                cache.insert(key, (icons.big, icons.small));
            }
            apply_icons(hwnd, icons);
            true
        }
        _ => false,
    }
}

#[cfg(not(windows))]
pub fn apply_default_window_icon<H: ComponentHandle>(_handle: &H) -> bool {
    false
}

static OVERLAY_OWNER_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// 启动时创建一个不可见、零尺寸、带 WS_EX_TOOLWINDOW 的 WS_POPUP owner 窗口。
/// 所有 Toast / 关机胶囊在显示前把 GWLP_HWNDPARENT 设为此 owner，Windows 不会为它们创建任务栏按钮或 Alt+Tab 项。
#[cfg(windows)]
pub fn init_overlay_owner() {
    use std::sync::atomic::Ordering;
    use windows::Win32::Foundation::HINSTANCE;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, SW_HIDE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };
    use windows::core::w;

    if OVERLAY_OWNER_HWND.load(Ordering::SeqCst) != 0 {
        return;
    }
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let hinstance = HINSTANCE(module.0);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            w!("STATIC"),
            w!("MD3NotifyOverlayOwner"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        ) else {
            return;
        };
        // 保持不可见（WS_POPUP 默认不带 WS_VISIBLE），只作为所有悬浮窗的 owner
        let _ = ShowWindow(hwnd, SW_HIDE);
        OVERLAY_OWNER_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    }
}

#[cfg(not(windows))]
pub fn init_overlay_owner() {}

#[cfg(windows)]
fn overlay_owner_hwnd() -> Option<windows::Win32::Foundation::HWND> {
    use std::sync::atomic::Ordering;
    let raw = OVERLAY_OWNER_HWND.load(Ordering::SeqCst);
    (raw != 0).then(|| windows::Win32::Foundation::HWND(raw as *mut core::ffi::c_void))
}

/// 确保当前线程已初始化 COM（接受 S_OK / S_FALSE / RPC_E_CHANGED_MODE）。
#[cfg(windows)]
fn ensure_com_initialized() -> bool {
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    hr == S_OK || hr == S_FALSE || hr == RPC_E_CHANGED_MODE
}

/// 让 ToastWindow / ShutdownPillWindow 成为不进任务栏、不进 Alt+Tab、不抢焦点（WS_EX_NOACTIVATE）
/// 且始终置顶（HWND_TOPMOST）的悬浮工具窗口；函数幂等，可在 `show()` 后、位置/尺寸更新后重复调用。
/// 首次或样式/owner 被 winit 冲掉时：先 `SW_HIDE` → 绑定隐藏 `WS_POPUP` owner → 改 `GWL_EXSTYLE`
/// （加 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`、移除 `WS_EX_APPWINDOW`）→ COM `ITaskbarList::HrInit()` +
/// `DeleteTab(hwnd)` → `SetWindowPos(HWND_TOPMOST, SWP_FRAMECHANGED | ... | SWP_NOACTIVATE)` →
/// `SW_SHOWNOACTIVATE`；样式/owner 已正确时仅执行轻量 `SetWindowPos(HWND_TOPMOST, ...)` 幂等校准。
#[allow(dead_code)]
#[cfg(windows)]
pub fn apply_no_activate_tool_window<H: ComponentHandle>(handle: &H) -> bool {
    apply_overlay_window_style(handle, false, None)
}

/// 定时关机倒计时胶囊专用：在无任务栏/不激活/置顶样式基础上叠加
/// `WS_EX_TRANSPARENT | WS_EX_LAYERED`，让鼠标悬停与点击直接穿透到下层窗口。
#[cfg(windows)]
pub fn apply_click_through_tool_window<H: ComponentHandle>(handle: &H) -> bool {
    apply_overlay_window_style(handle, true, None)
}

/// Toast 窗口专用：始终保持 `WS_EX_LAYERED` + `LWA_ALPHA(255)` 以支持跨进程透明穿透；
/// 当鼠标不在卡片上时追加 `WS_EX_TRANSPARENT`，让整个透明空白区域真正点击穿透下层软件；
/// 鼠标移到卡片上时移除 `WS_EX_TRANSPARENT`，允许 Slint 正常接收悬停与点击。
#[cfg(windows)]
pub fn apply_toast_overlay_window<H: ComponentHandle>(handle: &H, mouse_transparent: bool) -> bool {
    apply_overlay_window_style(handle, false, Some(mouse_transparent))
}

/// 关机倒计时气泡专用窗口子类：所有命中测试返回 HTTRANSPARENT（-1），
/// 让鼠标悬停/点击直接落到下层窗口的按钮或滚动条。
#[cfg(windows)]
unsafe extern "system" fn click_through_subclass_proc(
    hwnd: windows::Win32::Foundation::HWND,
    umsg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _uidsubclass: usize,
    _dwrefdata: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::Shell::DefSubclassProc;
    use windows::Win32::UI::WindowsAndMessaging::WM_NCHITTEST;
    if umsg == WM_NCHITTEST {
        return LRESULT(-1);
    }
    unsafe { DefSubclassProc(hwnd, umsg, wparam, lparam) }
}

#[cfg(windows)]
fn apply_overlay_window_style<H: ComponentHandle>(
    handle: &H,
    click_through: bool,
    toast_mouse_transparent: Option<bool>,
) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWLP_HWNDPARENT, GetWindowLongPtrW, HWND_TOPMOST, LWA_ALPHA, SW_HIDE,
        SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_APPWINDOW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    let window_handle = handle.window().window_handle();
    let Ok(raw) = window_handle.window_handle() else {
        return false;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win) => {
            let hwnd = HWND(win.hwnd.get() as *mut core::ffi::c_void);
            let want_transparent = click_through || toast_mouse_transparent.unwrap_or(false);
            let want_layered = click_through || toast_mouse_transparent.is_some();
            unsafe {
                if click_through {
                    use windows::Win32::UI::Shell::SetWindowSubclass;
                    let _ = SetWindowSubclass(hwnd, Some(click_through_subclass_proc), 0x4D44, 0);
                }
                let owner = overlay_owner_hwnd();
                let owner_ok = match owner {
                    Some(o) => GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) == o.0 as isize,
                    None => true,
                };
                let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let shape_mask = !(WS_EX_APPWINDOW.0 as isize
                    | WS_EX_TRANSPARENT.0 as isize
                    | WS_EX_LAYERED.0 as isize);
                let base_style =
                    (old & shape_mask) | WS_EX_TOOLWINDOW.0 as isize | WS_EX_NOACTIVATE.0 as isize;
                let mut new_style = base_style;
                if want_layered {
                    new_style |= WS_EX_LAYERED.0 as isize;
                }
                if want_transparent {
                    new_style |= WS_EX_TRANSPARENT.0 as isize;
                }
                let tool_ok = (old & shape_mask) == base_style;
                let style_ok = old == new_style;

                if !owner_ok || !tool_ok {
                    // 首次或样式/owner 被 winit 冲掉：隐藏重建归属/工具窗样式，避免任务栏闪现
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    let com_ok = ensure_com_initialized();
                    if let Some(o) = owner {
                        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, o.0 as isize);
                    }
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
                    if com_ok {
                        let taskbar: windows::core::Result<ITaskbarList> =
                            CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER);
                        if let Ok(taskbar) = taskbar {
                            let _ = taskbar.HrInit();
                            let _ = taskbar.DeleteTab(hwnd);
                        }
                    }
                    if want_layered {
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                    }
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                } else if !style_ok {
                    // 仅切换 WS_EX_TRANSPARENT（鼠标进出卡片）：不隐藏窗口，避免闪烁
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
                    if want_layered {
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                    }
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                } else {
                    if want_layered {
                        // 显式设置分层窗口 alpha=255，确保 Slint/Skia 透明表面可见
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                    }
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            true
        }
        _ => false,
    }
}

#[cfg(not(windows))]
pub fn apply_no_activate_tool_window<H: ComponentHandle>(_handle: &H) -> bool {
    false
}

#[cfg(not(windows))]
pub fn apply_click_through_tool_window<H: ComponentHandle>(_handle: &H) -> bool {
    false
}

#[cfg(not(windows))]
pub fn apply_toast_overlay_window<H: ComponentHandle>(
    _handle: &H,
    _mouse_transparent: bool,
) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_light_value_maps_dark() {
        assert!(apps_light_value_to_dark(0));
        assert!(!apps_light_value_to_dark(1));
        assert!(!apps_light_value_to_dark(42));
    }
}

/// 回收进程冷工作集（`SetProcessWorkingSetSize(GetCurrentProcess(), -1, -1)`）。
/// 在按需窗口销毁 / 通知卡片全部收空后调用一次，降低常驻内存的峰值残留。
pub fn trim_working_set() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

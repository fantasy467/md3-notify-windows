//! MD3E 系统主题适配：
//! - 读取 `HKCU\Control Panel\Desktop\WindowMetrics\MessageFont`（REG_BINARY / LOGFONTW，
//!   字节 28..92 为 UTF-16LE `lfFaceName`，遇 `\0` 截断），注入 Slint `Theme.font-family`；
//!   读取失败或为空时回退到 `"Segoe UI"`（全项目唯一允许出现的字体族回退值）。
//! - 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`
//!   （0 = Dark，1 = Light，失败默认 Light），注入 `Theme.dark`。
//! - 检测软件渲染路径（`SLINT_BACKEND` 含 software / RDP 远程会话）并关闭 `Theme.enable-shadows`。
//! - 通过 DWM `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND` 为 history / settings 独立窗口
//!   应用 Win11 原生圆角，不在 Slint 根布局画假透明留白。

use slint::ComponentHandle;

pub const FALLBACK_FONT_FAMILY: &str = "Segoe UI";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeSnapshot {
    pub font_family: String,
    pub dark: bool,
    pub enable_shadows: bool,
}

impl Default for ThemeSnapshot {
    fn default() -> Self {
        Self {
            font_family: FALLBACK_FONT_FAMILY.to_string(),
            dark: false,
            enable_shadows: true,
        }
    }
}

/// 解析 `MessageFont` 的 REG_BINARY（LOGFONTW 字节）中的字体族名。
/// LOGFONTW：前 28 字节为尺寸/字重/样式等字段，偏移 28..92 为 32 个 UTF-16LE 码元的 `lfFaceName`。
pub fn parse_message_font(bytes: &[u8]) -> Option<String> {
    const FACE_OFFSET: usize = 28;
    const FACE_BYTES: usize = 64; // LF_FACESIZE = 32 UTF-16 units
    if bytes.len() < FACE_OFFSET + 2 {
        return None;
    }
    let end = (FACE_OFFSET + FACE_BYTES).min(bytes.len());
    let slice = &bytes[FACE_OFFSET..end];
    let mut units = Vec::with_capacity(slice.len() / 2);
    for pair in slice.chunks_exact(2) {
        let unit = u16::from_le_bytes([pair[0], pair[1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    let name = String::from_utf16_lossy(&units).trim().trim_end_matches('\0').trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

pub fn apps_light_value_to_dark(value: u32) -> bool {
    // 0 = Dark, 1 = Light；其它异常值按 Light 处理
    value == 0
}

#[cfg(windows)]
fn read_message_font_bytes() -> Option<Vec<u8>> {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY,
    };

    let mut buf = [0u8; 128];
    let mut size = buf.len() as u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Desktop\\WindowMetrics"),
            w!("MessageFont"),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if res == ERROR_SUCCESS && size >= 30 {
        let len = (size as usize).min(buf.len());
        Some(buf[..len].to_vec())
    } else {
        None
    }
}

#[cfg(not(windows))]
fn read_message_font_bytes() -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn read_apps_use_light_theme() -> Option<u32> {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
    };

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
    let font_family = read_message_font_bytes()
        .and_then(|bytes| parse_message_font(&bytes))
        .unwrap_or_else(|| FALLBACK_FONT_FAMILY.to_string());
    let dark = read_apps_use_light_theme()
        .map(apps_light_value_to_dark)
        .unwrap_or(false);
    let enable_shadows = !is_software_rendering();
    ThemeSnapshot {
        font_family,
        dark,
        enable_shadows,
    }
}

macro_rules! inject_theme {
    ($global:expr, $snap:expr) => {{
        let g = $global;
        g.set_font_family($snap.font_family.as_str().into());
        g.set_dark($snap.dark);
        g.set_enable_shadows($snap.enable_shadows);
        g.set_keyboard_focus_mode(false);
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
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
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
        keybd_event, SetActiveWindow, SetFocus, KEYEVENTF_KEYUP, VK_MENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow,
        ShowWindowAsync, SwitchToThisWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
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
            unsafe {
                SetWindowSubclass(hwnd, Some(toast_hit_subclass_proc), 0x4D33, 0).as_bool()
            }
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
#[cfg(windows)]
pub fn apply_default_window_icon<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, LoadIconW, LoadImageW, SendMessageW, SetClassLongPtrW, SetWindowPos,
        HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LR_DEFAULTSIZE, LR_LOADFROMFILE,
        SM_CXICON, SM_CXSMICON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, WM_SETICON, GCLP_HICON, GCLP_HICONSM,
    };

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
            let hinst = HINSTANCE(module.0);
            let big_w = unsafe { GetSystemMetrics(SM_CXICON) }.max(32);
            let small_w = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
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
                            // LoadImageW 失败会返回 Err；0 句柄同样视为失败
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
                    // 2. 回退程序目录同目录 / assets 下的 app_icon.ico（按 16x16 / 32x32 加载）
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
            let big = load_at(big_w, big_w);
            let small = load_at(small_w, small_w).or_else(|| big);
            if big.is_none() && small.is_none() {
                return false;
            }
            unsafe {
                if let Some(icon) = big {
                    SendMessageW(
                        hwnd,
                        WM_SETICON,
                        Some(WPARAM(ICON_BIG as usize)),
                        Some(LPARAM(icon.0 as isize)),
                    );
                    let _ = SetClassLongPtrW(hwnd, GCLP_HICON, icon.0 as isize);
                }
                if let Some(icon) = small {
                    SendMessageW(
                        hwnd,
                        WM_SETICON,
                        Some(WPARAM(ICON_SMALL as usize)),
                        Some(LPARAM(icon.0 as isize)),
                    );
                    let _ = SetClassLongPtrW(hwnd, GCLP_HICONSM, icon.0 as isize);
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
    use windows::core::w;
    use windows::Win32::Foundation::HINSTANCE;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, ShowWindow, SW_HIDE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };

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
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    hr == S_OK || hr == S_FALSE || hr == RPC_E_CHANGED_MODE
}

/// 让 ToastWindow / ShutdownPillWindow 成为不进任务栏、不进 Alt+Tab、不抢焦点（WS_EX_NOACTIVATE）
/// 且始终置顶（HWND_TOPMOST）的悬浮工具窗口；函数幂等，可在 `show()` 后、位置/尺寸更新后重复调用。
/// 首次或样式/owner 被 winit 冲掉时：先 `SW_HIDE` → 绑定隐藏 `WS_POPUP` owner → 改 `GWL_EXSTYLE`
/// （加 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`、移除 `WS_EX_APPWINDOW`）→ COM `ITaskbarList::HrInit()` +
/// `DeleteTab(hwnd)` → `SetWindowPos(HWND_TOPMOST, SWP_FRAMECHANGED | ... | SWP_NOACTIVATE)` →
/// `SW_SHOWNOACTIVATE`；样式/owner 已正确时仅执行轻量 `SetWindowPos(HWND_TOPMOST, ...)` 幂等校准。
#[cfg(windows)]
pub fn apply_no_activate_tool_window<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_HWNDPARENT, GWL_EXSTYLE,
        HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
        SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    let window_handle = handle.window().window_handle();
    let Ok(raw) = window_handle.window_handle() else {
        return false;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win) => {
            let hwnd = HWND(win.hwnd.get() as *mut core::ffi::c_void);
            unsafe {
                let owner = overlay_owner_hwnd();
                let owner_ok = match owner {
                    Some(o) => GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) == o.0 as isize,
                    None => true,
                };
                let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let new_style = (old & !(WS_EX_APPWINDOW.0 as isize))
                    | WS_EX_TOOLWINDOW.0 as isize
                    | WS_EX_NOACTIVATE.0 as isize;
                let style_ok = old == new_style;
                // 仅当 owner 或工具窗口/不激活样式缺失（含被 winit 冲掉）时才隐藏并重建任务栏归属；
                // 已正确时走幂等轻量路径，避免重复 Hide/Show 造成闪烁。
                if !owner_ok || !style_ok {
                    // 1. 先隐藏，避免 Windows 在改样式/owner 前已生成任务栏按钮
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    // 2. 确保 COM 套间已初始化（接受 S_OK / S_FALSE / RPC_E_CHANGED_MODE）
                    let com_ok = ensure_com_initialized();
                    // 3. 绑定隐藏 WS_POPUP owner，彻底归属到不显示任务栏的悬浮组
                    if let Some(o) = owner {
                        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, o.0 as isize);
                    }
                    // 4. 设置工具窗口 + 不激活扩展样式，并移除 APPWINDOW
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
                    // 5. COM ITaskbarList 删除任务栏按钮
                    if com_ok {
                        let taskbar: windows::core::Result<ITaskbarList> =
                            CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER);
                        if let Ok(taskbar) = taskbar {
                            let _ = taskbar.HrInit();
                            let _ = taskbar.DeleteTab(hwnd);
                        }
                    }
                }
                // 6. 始终以 HWND_TOPMOST 置顶并让扩展样式生效（不移动、不改尺寸、不激活）
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                // 7. 仅当刚修复归属/样式时以不激活方式重新显示
                if !owner_ok || !style_ok {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_message_font_reads_utf16le_face_name() {
        let mut blob = vec![0u8; 92];
        let face: Vec<u16> = "Microsoft YaHei UI".encode_utf16().collect();
        for (i, u) in face.iter().enumerate() {
            let b = u.to_le_bytes();
            blob[28 + i * 2] = b[0];
            blob[28 + i * 2 + 1] = b[1];
        }
        assert_eq!(parse_message_font(&blob).as_deref(), Some("Microsoft YaHei UI"));
    }

    #[test]
    fn parse_message_font_empty_and_short_fallback() {
        assert_eq!(parse_message_font(&[]), None);
        assert_eq!(parse_message_font(&vec![0u8; 92]), None);
    }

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

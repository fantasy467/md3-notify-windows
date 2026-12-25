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

pub fn apply_to_toast(win: &crate::toast_ui::ToastWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::toast_ui::Theme>(), snap);
}

pub fn apply_to_history(win: &crate::history_ui::HistoryWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::history_ui::Theme>(), snap);
}

pub fn apply_to_settings(win: &crate::settings_ui::SettingsWindow, snap: &ThemeSnapshot) {
    inject_theme!(win.global::<crate::settings_ui::Theme>(), snap);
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

/// 为设置 / 历史等普通窗口显式设置与可执行文件资源（build.rs 嵌入的 `assets/app_icon.ico`，资源 ID 1）
/// 一致的大/小窗口图标，确保任务栏按钮与 Alt+Tab 显示蓝色铃铛图标。
#[cfg(windows)]
pub fn apply_default_window_icon<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadIconW, SendMessageW, ICON_BIG, ICON_SMALL, WM_SETICON,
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
            let Ok(icon) = (unsafe { LoadIconW(Some(hinst), PCWSTR(1 as *const u16)) }) else {
                return false;
            };
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(icon.0 as isize)),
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

/// 让 ToastWindow / ShutdownPillWindow 成为不进任务栏、不进 Alt+Tab 且不抢焦点（WS_EX_NOACTIVATE）的悬浮工具窗口。
/// 需在窗口 `show()` 后调用（此时原生 HWND 已创建）。
/// 顺序：先 `SW_HIDE` → 改 `GWL_EXSTYLE`（加 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`、移除 `WS_EX_APPWINDOW`）
/// → COM `ITaskbarList::HrInit()` + `DeleteTab(hwnd)` → `SetWindowPos(SWP_FRAMECHANGED | ... | SWP_NOACTIVATE)`
/// → `SW_SHOWNOACTIVATE` 显示；避免 Windows 在改样式前就为窗口创建任务栏按钮。
#[cfg(windows)]
pub fn apply_no_activate_tool_window<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
        WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    let window_handle = handle.window().window_handle();
    let Ok(raw) = window_handle.window_handle() else {
        return false;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win) => {
            let hwnd = HWND(win.hwnd.get() as *mut core::ffi::c_void);
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                // 1. 先隐藏，防止 Windows 在改样式前已生成任务栏按钮
                let _ = ShowWindow(hwnd, SW_HIDE);
                // 2. 设置工具窗口 + 不激活扩展样式，并移除 APPWINDOW
                let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let new_style = (old & !(WS_EX_APPWINDOW.0 as isize))
                    | WS_EX_TOOLWINDOW.0 as isize
                    | WS_EX_NOACTIVATE.0 as isize;
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
                // 3. COM ITaskbarList 删除任务栏按钮
                let taskbar: windows::core::Result<ITaskbarList> =
                    CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER);
                if let Ok(taskbar) = taskbar {
                    let _ = taskbar.HrInit();
                    let _ = taskbar.DeleteTab(hwnd);
                }
                // 4. 让扩展样式生效（不移动、不改尺寸、不改 Z 序、不激活）
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                // 5. 以不激活方式重新显示
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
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

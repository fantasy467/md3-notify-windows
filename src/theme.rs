//! MD3E 系统主题适配：
//! - 读取当前生效的系统消息字体（`SystemParametersInfoW(SPI_GETNONCLIENTMETRICS).lfMessageFont`，
//!   失败回退 `HKCU\Control Panel\Desktop\WindowMetrics\MessageFont` LOGFONTW 的 face + weight），
//!   将 GDI 面名（如 `Microsoft YaHei UI Semibold`）解析为 Fontique 字体族并注册本地字体文件；
//!   字重通过 `Theme.font-weight-offset` 叠加到 MD3 字阶上，支持 noMeiryoUI 任意字体与运行中热切换。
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
    /// Windows 系统 UI 字体字重（lfWeight 100..900），用于相对 MD3 字阶做偏移
    pub font_weight: i32,
    pub dark: bool,
    pub enable_shadows: bool,
}

impl Default for ThemeSnapshot {
    fn default() -> Self {
        Self {
            font_family: FALLBACK_FONT_FAMILY.to_string(),
            font_weight: 400,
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
    let name = String::from_utf16_lossy(&units)
        .trim()
        .trim_end_matches('\0')
        .trim()
        .to_string();
    if name.is_empty() { None } else { Some(name) }
}

/// 解析完整 LOGFONTW：字体面名 + 字重（偏移 16..20，i32 LE，钳制到 100..900）。
pub fn parse_message_font_info(bytes: &[u8]) -> Option<(String, i32)> {
    let face = parse_message_font(bytes)?;
    let weight = if bytes.len() >= 20 {
        let raw = i32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        if (100..=900).contains(&raw) { raw } else { 400 }
    } else {
        400
    };
    Some((face, weight))
}

pub fn apps_light_value_to_dark(value: u32) -> bool {
    // 0 = Dark, 1 = Light；其它异常值按 Light 处理
    value == 0
}

#[cfg(windows)]
fn read_message_font_bytes() -> Option<Vec<u8>> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::core::w;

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
fn utf16_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
        .trim()
        .trim_end_matches('\0')
        .trim()
        .to_string()
}

/// 读取当前生效的系统消息字体（优先实时 NONCLIENTMETRICS，回退注册表 MessageFont）。
#[cfg(windows)]
fn read_message_font_info() -> Option<(String, i32)> {
    use windows::Win32::UI::WindowsAndMessaging::{
        NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        SystemParametersInfoW,
    };
    unsafe {
        let mut ncm: NONCLIENTMETRICSW = std::mem::zeroed();
        ncm.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        if SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            ncm.cbSize,
            Some(&mut ncm as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            let face = utf16_buf_to_string(&ncm.lfMessageFont.lfFaceName);
            if !face.is_empty() {
                let weight = if (100..=900).contains(&ncm.lfMessageFont.lfWeight) {
                    ncm.lfMessageFont.lfWeight
                } else {
                    400
                };
                return Some((face, weight));
            }
        }
    }
    read_message_font_bytes().and_then(|bytes| parse_message_font_info(&bytes))
}

#[cfg(windows)]
fn strip_font_type_suffix(name: &str) -> &str {
    if let Some(idx) = name.rfind(" (") {
        if name[idx..].contains("Type") || name[idx..].contains("OpenType") {
            return name[..idx].trim();
        }
    }
    name.trim()
}

/// 注册表 Fonts 键中的值名（如“微软雅黑 Semibold & Microsoft YaHei UI Semibold (TrueType)”或
/// `HarmonyOS_Sans_SC.ttf`）对应当前 GDI 字体面名的匹配分数（0 = 不匹配）。
#[cfg(windows)]
fn font_registry_name_match_score(value_name: &str, face: &str) -> u32 {
    fn norm(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect()
    }
    let base = strip_font_type_suffix(value_name);
    let face_lower = face.to_lowercase();
    let stripped_lower = strip_style_suffix(face).to_lowercase();
    let mut best = 0u32;
    for part in base.split('&') {
        let p = part.trim();
        let lower = p.to_lowercase();
        if lower == face_lower {
            best = best.max(100);
        } else if lower.starts_with(&face_lower) {
            if lower[face_lower.len()..].starts_with(' ') {
                best = best.max(80);
            }
        } else if !stripped_lower.is_empty() && lower == stripped_lower {
            best = best.max(95);
        } else if !stripped_lower.is_empty() && lower.starts_with(&stripped_lower) {
            let rest = &lower[stripped_lower.len()..];
            if rest.starts_with(' ') || rest.starts_with('-') || rest.starts_with('_') {
                best = best.max(70);
            }
        }
    }
    if best == 0 {
        let base_norm = norm(base);
        let face_norm = norm(face);
        let stripped_norm = norm(&strip_style_suffix(face));
        if !face_norm.is_empty() && base_norm == face_norm {
            best = 65;
        } else if !stripped_norm.is_empty() && base_norm == stripped_norm {
            best = 60;
        } else if !stripped_norm.is_empty() && base_norm.contains(&stripped_norm) {
            best = 40;
        } else if !face_norm.is_empty() && base_norm.contains(&face_norm) {
            best = 35;
        }
    }
    best
}

#[cfg(windows)]
fn resolve_font_file_path(raw: &str) -> Option<std::path::PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let p = std::path::PathBuf::from(trimmed);
    if p.is_file() {
        return Some(p);
    }
    if p.is_absolute() {
        return None;
    }
    let filename = p.file_name()?;
    if let Some(windir) = std::env::var_os("WINDIR") {
        let candidate = std::path::PathBuf::from(windir)
            .join("Fonts")
            .join(filename);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let candidate = std::path::PathBuf::from(local)
            .join("Microsoft")
            .join("Windows")
            .join("Fonts")
            .join(filename);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(windows)]
fn lookup_font_file_in_hive(
    root: windows::Win32::System::Registry::HKEY,
    face: &str,
) -> Option<std::path::PathBuf> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    };
    use windows::core::{PWSTR, w};
    let mut hkey = HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            root,
            w!("Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts"),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
    };
    if opened != ERROR_SUCCESS {
        return None;
    }
    let mut found = None;
    let mut best_score = 0u32;
    for index in 0..4096u32 {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        let mut val_buf = [0u16; 512];
        let mut val_bytes = (val_buf.len() * 2) as u32;
        let mut value_type = 0u32;
        let res = unsafe {
            RegEnumValueW(
                hkey,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut value_type),
                Some(val_buf.as_mut_ptr() as *mut u8),
                Some(&mut val_bytes),
            )
        };
        if res != ERROR_SUCCESS {
            break;
        }
        if value_type != REG_SZ.0 {
            continue;
        }
        let value_name =
            String::from_utf16_lossy(&name_buf[..(name_len as usize).min(name_buf.len())]);
        let score = font_registry_name_match_score(&value_name, face);
        if score == 0 || score <= best_score {
            continue;
        }
        let chars = ((val_bytes as usize) / 2).min(val_buf.len());
        let value_data = utf16_buf_to_string(&val_buf[..chars]);
        if let Some(path) = resolve_font_file_path(&value_data) {
            best_score = score;
            found = Some(path);
            if score >= 95 {
                break;
            }
        }
    }
    let _ = unsafe { RegCloseKey(hkey) };
    found
}

#[cfg(windows)]
fn find_font_file_for_face(face: &str) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    lookup_font_file_in_hive(HKEY_CURRENT_USER, face)
        .or_else(|| lookup_font_file_in_hive(HKEY_LOCAL_MACHINE, face))
}

#[cfg(windows)]
fn strip_style_suffix(face: &str) -> String {
    const STYLE_SUFFIXES: &[&str] = &[
        "Semilight",
        "Semibold",
        "SemiBold",
        "ExtraBold",
        "ExtraLight",
        "DemiBold",
        "UltraLight",
        "Regular",
        "Italic",
        "Medium",
        "Normal",
        "Heavy",
        "Black",
        "Light",
        "Thin",
        "Bold",
    ];
    let mut stripped = face.trim().to_string();
    loop {
        let mut changed = false;
        for suffix in STYLE_SUFFIXES {
            for sep in [" ", "-", "_"] {
                let tail = format!("{sep}{suffix}");
                if stripped.to_lowercase().ends_with(&tail.to_lowercase()) {
                    let cut = stripped.len() - tail.len();
                    if cut > 0 {
                        stripped = stripped[..cut].trim().to_string();
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    stripped
}

#[cfg(windows)]
fn pick_family_from_names(names: &[String], face: &str) -> Option<String> {
    let face_lower = face.to_lowercase();
    // 1. 完全同名（部分字体把 Semibold/Medium 作为独立族名）
    if let Some(exact) = names.iter().find(|n| n.to_lowercase() == face_lower) {
        return Some(exact.clone());
    }
    // 2. GDI 面名 = DirectWrite 族名 + 样式后缀（如 Microsoft YaHei UI Semibold → Microsoft YaHei UI）
    let mut best: Option<&String> = None;
    for name in names {
        let lower = name.to_lowercase();
        if lower.is_empty() {
            continue;
        }
        if let Some(rest) = face_lower.strip_prefix(&lower) {
            if rest.starts_with(' ') && rest.trim().len() > 0 {
                if best
                    .map(|b| name.chars().count() > b.chars().count())
                    .unwrap_or(true)
                {
                    best = Some(name);
                }
            }
        }
    }
    if let Some(name) = best {
        return Some(name.clone());
    }
    // 3. 去掉常见样式后缀后精确匹配族名
    let stripped = strip_style_suffix(face);
    if !stripped.is_empty() && stripped.to_lowercase() != face_lower {
        if let Some(exact) = names
            .iter()
            .find(|n| n.to_lowercase() == stripped.to_lowercase())
        {
            return Some(exact.clone());
        }
    }
    None
}

#[cfg(windows)]
fn slint_family_names() -> Vec<String> {
    let mut collection = slint::fontique_012::shared_collection();
    collection.family_names().map(str::to_string).collect()
}

#[cfg(windows)]
fn register_slint_font_file(path: &std::path::Path) -> bool {
    use std::sync::{Mutex, OnceLock};
    static REGISTERED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    let key = path.to_string_lossy().to_string();
    let cache = REGISTERED.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if guard.contains(&key) {
            return false;
        }
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let blob = slint::fontique_012::fontique::Blob::new(std::sync::Arc::new(bytes));
    let mut collection = slint::fontique_012::shared_collection();
    let added = collection.register_fonts(blob, None);
    if added.is_empty() {
        return false;
    }
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key);
    true
}

/// 将 GDI 面名解析为 Slint/Fontique 可识别的字体族：
/// 1) 在 Slint 已加载的系统字体集合中做族名匹配；
/// 2) 若含样式后缀或属于 HKCU/本地用户字体导致 Fontique 未收录，按注册表定位字体文件并注册进 Slint 字体集合；
/// 3) 仍失败则去掉样式后缀后回退，最后回退 Segoe UI。
#[cfg(windows)]
fn resolve_slint_font_family(face: &str) -> String {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();
    let face = face.trim();
    if face.is_empty() {
        return FALLBACK_FONT_FAMILY.to_string();
    }
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(hit) = cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(face)
        .cloned()
    {
        return hit;
    }
    let names = slint_family_names();
    let mut chosen = pick_family_from_names(&names, face);
    if chosen.is_none() {
        if let Some(path) = find_font_file_for_face(face) {
            if register_slint_font_file(&path) {
                let refreshed = slint_family_names();
                chosen = pick_family_from_names(&refreshed, face);
            }
        }
    }
    let resolved = chosen.unwrap_or_else(|| {
        let stripped = strip_style_suffix(face);
        if stripped.is_empty() {
            face.to_string()
        } else {
            stripped
        }
    });
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(face.to_string(), resolved.clone());
    resolved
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

#[cfg(windows)]
fn log_font_resolution(face: &str, weight: i32, resolved: &str) {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    static LAST: OnceLock<Mutex<String>> = OnceLock::new();
    let key = format!("{face}|{weight}|{resolved}");
    let last = LAST.get_or_init(|| Mutex::new(String::new()));
    {
        let mut guard = last.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == key {
            return;
        }
        *guard = key.clone();
    }
    let Some(temp) = std::env::var_os("TEMP").or_else(|| std::env::var_os("TMP")) else {
        return;
    };
    let path = std::path::PathBuf::from(temp).join("md3-notify-rust-font.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "face={face} weight={weight} -> family={resolved}");
    }
}

pub fn snapshot() -> ThemeSnapshot {
    #[cfg(windows)]
    let (font_family, font_weight) = match read_message_font_info() {
        Some((face, weight)) => {
            let resolved = resolve_slint_font_family(&face);
            log_font_resolution(&face, weight, &resolved);
            (resolved, weight)
        }
        None => (FALLBACK_FONT_FAMILY.to_string(), 400),
    };
    #[cfg(not(windows))]
    let (font_family, font_weight) = (FALLBACK_FONT_FAMILY.to_string(), 400);
    let dark = read_apps_use_light_theme()
        .map(apps_light_value_to_dark)
        .unwrap_or(false);
    let enable_shadows = !is_software_rendering();
    ThemeSnapshot {
        font_family,
        font_weight,
        dark,
        enable_shadows,
    }
}

macro_rules! inject_theme {
    ($global:expr, $snap:expr) => {{
        let g = $global;
        g.set_font_family($snap.font_family.as_str().into());
        g.set_font_weight_offset($snap.font_weight - 400);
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
#[cfg(windows)]
pub fn apply_default_window_icon<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GCLP_HICON, GCLP_HICONSM, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON,
        LR_DEFAULTCOLOR, LR_DEFAULTSIZE, LR_LOADFROMFILE, LoadIconW, LoadImageW, SM_CXICON,
        SM_CXSMICON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SendMessageW, SetClassLongPtrW, SetWindowPos, WM_SETICON,
    };
    use windows::core::PCWSTR;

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
#[cfg(windows)]
pub fn apply_no_activate_tool_window<H: ComponentHandle>(handle: &H) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWLP_HWNDPARENT, GetWindowLongPtrW, HWND_TOPMOST, SW_HIDE, SW_SHOWNOACTIVATE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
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
        assert_eq!(
            parse_message_font(&blob).as_deref(),
            Some("Microsoft YaHei UI")
        );
    }

    #[test]
    fn parse_message_font_info_reads_weight() {
        let mut blob = vec![0u8; 92];
        let face: Vec<u16> = "Microsoft YaHei UI Semibold".encode_utf16().collect();
        for (i, u) in face.iter().enumerate() {
            blob[28 + i * 2..30 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        blob[16..20].copy_from_slice(&600i32.to_le_bytes());
        assert_eq!(
            parse_message_font_info(&blob),
            Some(("Microsoft YaHei UI Semibold".to_string(), 600))
        );
        blob[16..20].copy_from_slice(&0i32.to_le_bytes());
        assert_eq!(parse_message_font_info(&blob).map(|(_, w)| w), Some(400));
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

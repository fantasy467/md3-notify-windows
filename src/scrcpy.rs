//! scrcpy 投屏窗口秒显秒隐 + 全局热键。
//!
//! - 全局热键：隐藏消息窗口 + `RegisterHotKey`（默认 `Alt+.`），`WM_HOTKEY` 经 channel 交给主线程；
//! - 显隐切换：`EnumWindows` 找到 `scrcpy.exe` 的顶层窗口，用 `ShowWindow` / `SetForegroundWindow`
//!   隐藏或恢复，不结束进程、不断开投屏；
//! - 隐藏态由主线程把托盘图标切换为 `assets/app_icon_hidden.ico`。

use crate::msg_window::{self, MessageWindowHandle, WindowEvent};

const HOTKEY_CLASS_NAME: &str = "Md3NotifyHotkeyWindow";
const HOTKEY_ID: i32 = 0x4D33; // 'M3'

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleOutcome {
    Hidden,
    Shown,
    NotFound,
}

/// 解析热键字符串（如 `Alt+.`、`Ctrl+Shift+F9`）→ `(HOT_KEY_MODIFIERS, vk)`。
pub fn parse_hotkey(spec: &str) -> Result<(u32, u32), String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("热键为空".to_string());
    }
    let mut modifiers = MOD_NOREPEAT;
    let parts: Vec<&str> = trimmed.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return Err("热键为空".to_string());
    }
    let mut vk: Option<u32> = None;
    for part in parts {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "alt" => modifiers |= MOD_ALT,
            "ctrl" | "control" => modifiers |= MOD_CONTROL,
            "shift" => modifiers |= MOD_SHIFT,
            "win" | "super" | "meta" | "windows" => modifiers |= MOD_WIN,
            _ => {
                if vk.is_some() {
                    return Err(format!("热键包含多个主键：{spec}"));
                }
                vk = Some(parse_key(part)?);
            }
        }
    }
    let vk = vk.ok_or_else(|| format!("热键缺少主键：{spec}"))?;
    Ok((modifiers, vk))
}

fn parse_key(token: &str) -> Result<u32, String> {
    let lower = token.to_ascii_lowercase();
    if let Some(num) = lower.strip_prefix('f') {
        if let Ok(n) = num.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Ok(0x70 + n - 1);
            }
        }
    }
    let named = match lower.as_str() {
        "space" => Some(0x20),
        "tab" => Some(0x09),
        "enter" | "return" => Some(0x0D),
        "esc" | "escape" => Some(0x1B),
        "backspace" => Some(0x08),
        "insert" => Some(0x2D),
        "delete" | "del" => Some(0x2E),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "up" => Some(0x26),
        "down" => Some(0x28),
        "left" => Some(0x25),
        "right" => Some(0x27),
        "printscreen" | "prtsc" => Some(0x2C),
        "pause" => Some(0x13),
        "period" | "dot" | "." => Some(0xBE),
        "comma" | "," => Some(0xBC),
        "plus" | "+" => Some(0xBB),
        "minus" | "-" => Some(0xBD),
        "slash" | "/" => Some(0xBF),
        "backslash" | "\\" => Some(0xDC),
        "semicolon" | ";" => Some(0xBA),
        "quote" | "'" => Some(0xDE),
        "bracketleft" | "[" => Some(0xDB),
        "bracketright" | "]" => Some(0xDD),
        "backquote" | "`" => Some(0xC0),
        _ => None,
    };
    if let Some(vk) = named {
        return Ok(vk);
    }
    let mut chars = token.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Ok(c.to_ascii_uppercase() as u32);
        }
    }
    Err(format!("不支持的按键：{token}"))
}

pub struct HotkeyHandle {
    events: MessageWindowHandle,
}

impl HotkeyHandle {
    pub fn start(spec: &str) -> Result<Self, String> {
        let (modifiers, vk) = parse_hotkey(spec)?;
        let events = msg_window::spawn(
            HOTKEY_CLASS_NAME,
            false,
            vec![(HOTKEY_ID, modifiers, vk)],
        )?;
        Ok(Self { events })
    }

    /// 非阻塞消费热键事件（channel 中的 `WM_HOTKEY`）
    pub fn drain_toggles(&self) -> usize {
        let mut count = 0usize;
        while let Ok(ev) = self.events.rx.try_recv() {
            if let WindowEvent::Hotkey(id) = ev {
                if id == HOTKEY_ID {
                    count += 1;
                }
            }
        }
        count
    }
}

/// 管理 scrcpy 顶层窗口的显隐状态（不结束进程）。
#[derive(Default)]
pub struct ScrcpyController {
    /// 由本程序隐藏的窗口句柄（通常只有 1 个投屏窗口）
    hidden: Vec<isize>,
}

impl ScrcpyController {
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前是否处于「已隐藏」状态（托盘图标据此联动）
    pub fn is_hidden(&self) -> bool {
        #[cfg(windows)]
        {
            self.hidden.iter().any(|h| is_window_alive(*h))
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn toggle(&mut self) -> ToggleOutcome {
        #[cfg(windows)]
        {
            imp::toggle(self)
        }
        #[cfg(not(windows))]
        {
            let _ = self;
            ToggleOutcome::NotFound
        }
    }
}

#[cfg(windows)]
pub fn is_window_alive(hwnd_raw: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;
    unsafe { IsWindow(Some(HWND(hwnd_raw as *mut core::ffi::c_void))).as_bool() }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow,
        ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
    };

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let list = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
        if is_scrcpy_window(hwnd) {
            list.push(hwnd.0 as isize);
        }
        BOOL(1)
    }

    fn window_text(hwnd: HWND) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let written = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if written <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..written as usize])
    }

    fn window_class(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let written = unsafe { GetClassNameW(hwnd, &mut buf) };
        if written <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..written as usize])
    }

    fn process_exe_name(hwnd: HWND) -> Option<String> {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 {
            return None;
        }
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_FORMAT(0),
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        };
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(process) };
        result.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(|s| s.to_string())
    }

    fn is_scrcpy_window(hwnd: HWND) -> bool {
        let title = window_text(hwnd);
        if title.is_empty() {
            return false;
        }
        if let Some(exe) = process_exe_name(hwnd) {
            if exe.eq_ignore_ascii_case("scrcpy.exe") {
                return true;
            }
        }
        // 兜底：scrcpy 2.x 基于 SDL2，类名 SDL_app；仅在标题含 scrcpy 时命中
        window_class(hwnd).eq_ignore_ascii_case("SDL_app")
            && title.to_ascii_lowercase().contains("scrcpy")
    }

    fn find_scrcpy_windows() -> Vec<isize> {
        let mut list: Vec<isize> = Vec::new();
        let _ = unsafe {
            EnumWindows(
                Some(enum_proc),
                LPARAM(&mut list as *mut Vec<isize> as isize),
            )
        };
        list
    }

    fn show_window(hwnd_raw: isize) {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(hwnd);
            let _ = BringWindowToTop(hwnd);
        }
    }

    fn hide_window(hwnd_raw: isize) {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }

    fn is_visible(hwnd_raw: isize) -> bool {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe { IsWindowVisible(hwnd).as_bool() }
    }

    fn is_alive(hwnd_raw: isize) -> bool {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe { IsWindow(Some(hwnd)).as_bool() }
    }

    pub fn toggle(controller: &mut ScrcpyController) -> ToggleOutcome {
        controller.hidden.retain(|h| is_alive(*h));

        // 1. 之前被我们隐藏的窗口仍存在 → 恢复显示并置前
        if !controller.hidden.is_empty() {
            for hwnd in controller.hidden.drain(..) {
                show_window(hwnd);
            }
            return ToggleOutcome::Shown;
        }

        // 2. 查找当前 scrcpy 顶层窗口
        let found = find_scrcpy_windows();
        if found.is_empty() {
            return ToggleOutcome::NotFound;
        }

        let visible: Vec<isize> = found.iter().copied().filter(|h| is_visible(*h)).collect();
        if !visible.is_empty() {
            for hwnd in &visible {
                hide_window(*hwnd);
                controller.hidden.push(*hwnd);
            }
            ToggleOutcome::Hidden
        } else {
            // 窗口存在但不可见（例如被最小化到后台/上次残留）→ 显示出来
            for hwnd in &found {
                show_window(*hwnd);
            }
            ToggleOutcome::Shown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_default_hotkey() {
        let (mods, vk) = parse_hotkey("Alt+.").unwrap();
        assert_eq!(mods, MOD_ALT | MOD_NOREPEAT);
        assert_eq!(vk, 0xBE);
    }

    #[test]
    fn parse_ctrl_shift_f9() {
        let (mods, vk) = parse_hotkey("Ctrl+Shift+F9").unwrap();
        assert_eq!(mods, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT);
        assert_eq!(vk, 0x78);
    }
}
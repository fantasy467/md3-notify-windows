//! scrcpy 投屏窗口秒显秒隐 + 全局热键。
//!
//! - 全局热键：隐藏消息窗口 + `RegisterHotKey`（默认 `Alt+.`），`WM_HOTKEY` 经 channel 交给主线程；
//! - 显隐切换：`EnumWindows` 找到 `scrcpy.exe` 的顶层窗口，用 `ShowWindow` / `SetForegroundWindow`
//!   隐藏或恢复，不结束进程、不断开投屏；
//! - 未找到运行中的投屏窗口时，按 `ScrcpyExePath` → 程序目录 `scrcpy\scrcpy.exe` → `PATH` →
//!   常见目录查找 `scrcpy.exe`，用 `ScrcpyArgs` + `CREATE_NO_WINDOW` 自动拉起投屏；
//! - 隐藏态由主线程把托盘图标切换为 `assets/app_icon_hidden.ico`。

use crate::config::AppConfig;
use crate::msg_window::{self, MessageWindowHandle, WindowEvent};
use std::path::Path;
use std::time::{Duration, Instant};

const HOTKEY_CLASS_NAME: &str = "Md3NotifyHotkeyWindow";
const HOTKEY_ID: i32 = 0x4D33; // 'M3'

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToggleOutcome {
    Hidden,
    Shown,
    NotFound,
    /// 未找到现有窗口，已按配置自动拉起 scrcpy（附可执行文件路径）
    Launching(String),
    /// 找到 scrcpy.exe 但拉起失败（附错误信息）
    LaunchFailed(String),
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
    /// 最近一次自动拉起投屏的时间，避免窗口出现前的连按重复启动
    last_launch: Option<Instant>,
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

    /// 重新启动投屏：结束现有 scrcpy.exe 后按配置重新拉起
    pub fn restart(&mut self, base_dir: &Path, cfg: &AppConfig) -> ToggleOutcome {
        #[cfg(windows)]
        {
            imp::restart(self, base_dir, cfg)
        }
        #[cfg(not(windows))]
        {
            let _ = (self, base_dir, cfg);
            ToggleOutcome::NotFound
        }
    }

    /// 唤起当前已存在的投屏窗口（不重新拉起）；用于通知卡片点击动作回退
    pub fn show_existing(&mut self) -> bool {
        #[cfg(windows)]
        {
            imp::show_existing(self)
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn toggle(&mut self, base_dir: &Path, cfg: &AppConfig) -> ToggleOutcome {
        #[cfg(windows)]
        {
            imp::toggle(self, base_dir, cfg)
        }
        #[cfg(not(windows))]
        {
            let _ = (self, base_dir, cfg);
            ToggleOutcome::NotFound
        }
    }
}

/// 唤起匹配来源名称的已有应用窗口（按进程名或窗口标题忽略大小写匹配）
pub fn focus_app_window(source: &str) -> bool {
    #[cfg(windows)]
    {
        imp::focus_app_window(source)
    }
    #[cfg(not(windows))]
    {
        let _ = source;
        false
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
    use std::path::PathBuf;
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

    /// 按配置顺序解析本地 `scrcpy.exe`：
    /// `ScrcpyExePath` → 程序目录 `scrcpy\scrcpy.exe` → `PATH` → 常见安装目录。
    fn resolve_scrcpy_exe(base_dir: &Path, configured: &str) -> Option<PathBuf> {
        let configured = configured.trim();
        if !configured.is_empty() {
            let direct = PathBuf::from(configured);
            if direct.is_file() {
                return Some(direct);
            }
            if !direct.is_absolute() {
                let relative = base_dir.join(configured);
                if relative.is_file() {
                    return Some(relative);
                }
            }
        }

        let bundled = base_dir.join("scrcpy").join("scrcpy.exe");
        if bundled.is_file() {
            return Some(bundled);
        }

        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                let candidate = dir.join("scrcpy.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        let mut candidates: Vec<PathBuf> = vec![
            PathBuf::from(r"D:\MD3Notify\scrcpy\scrcpy.exe"),
            PathBuf::from(r"D:\scrcpy\scrcpy.exe"),
            PathBuf::from(r"C:\scrcpy\scrcpy.exe"),
            PathBuf::from(r"C:\Tools\scrcpy\scrcpy.exe"),
        ];
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
            let root = PathBuf::from(local_appdata);
            candidates.push(root.join("Microsoft").join("WinGet").join("Links").join("scrcpy.exe"));
        }
        candidates.into_iter().find(|candidate| candidate.is_file())
    }

    fn has_device_selector(args: &[String]) -> bool {
        args.iter().any(|arg| {
            matches!(arg.as_str(), "-s" | "--serial" | "-d" | "-e")
                || arg.starts_with("--serial=")
                || (!arg.starts_with("--") && arg.starts_with("-s") && arg.len() > 2)
        })
    }

    fn spawn_scrcpy(exe: &Path, cfg: &AppConfig) -> Result<(), String> {
        use std::process::{Command, Stdio};

        let mut args = tokenize_args(&cfg.scrcpy_args);
        let serial = cfg.scrcpy_serial.trim();
        if !serial.is_empty() && !has_device_selector(&args) {
            let mut prefixed = vec!["-s".to_string(), serial.to_string()];
            prefixed.extend(args);
            args = prefixed;
        }

        let mut cmd = Command::new(exe);
        cmd.args(&args);
        if let Some(parent) = exe.parent() {
            if parent.as_os_str().len() > 0 {
                cmd.current_dir(parent);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.spawn()
            .map(|_| ())
            .map_err(|e| format!("启动 scrcpy 失败（{}）：{e}", exe.display()))
    }

    fn auto_launch(controller: &mut ScrcpyController, base_dir: &Path, cfg: &AppConfig) -> ToggleOutcome {
        if controller
            .last_launch
            .map(|at| at.elapsed() < Duration::from_secs(4))
            .unwrap_or(false)
        {
            return ToggleOutcome::Launching(String::new());
        }
        let Some(exe) = resolve_scrcpy_exe(base_dir, &cfg.scrcpy_exe_path) else {
            return ToggleOutcome::NotFound;
        };
        match spawn_scrcpy(&exe, cfg) {
            Ok(()) => {
                controller.last_launch = Some(Instant::now());
                ToggleOutcome::Launching(exe.display().to_string())
            }
            Err(err) => ToggleOutcome::LaunchFailed(err),
        }
    }

    struct AppSearch {
        needle: String,
        found: Option<isize>,
    }

    unsafe extern "system" fn enum_app_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut AppSearch) };
        if !unsafe { IsWindowVisible(hwnd).as_bool() } {
            return BOOL(1);
        }
        let title = window_text(hwnd).to_lowercase();
        let exe = process_exe_name(hwnd).unwrap_or_default().to_lowercase();
        if title.contains(&search.needle) || exe.contains(&search.needle) {
            search.found = Some(hwnd.0 as isize);
            return BOOL(0);
        }
        BOOL(1)
    }

    pub fn focus_app_window(source: &str) -> bool {
        let needle = source.trim().to_lowercase();
        if needle.is_empty() {
            return false;
        }
        let mut search = AppSearch {
            needle,
            found: None,
        };
        let _ = unsafe {
            EnumWindows(
                Some(enum_app_proc),
                LPARAM(&mut search as *mut AppSearch as isize),
            )
        };
        if let Some(hwnd) = search.found {
            show_window(hwnd);
            true
        } else {
            false
        }
    }

    pub fn show_existing(controller: &mut ScrcpyController) -> bool {
        controller.hidden.retain(|h| is_alive(*h));
        if !controller.hidden.is_empty() {
            for hwnd in controller.hidden.drain(..) {
                show_window(hwnd);
            }
            return true;
        }
        let found = find_scrcpy_windows();
        if found.is_empty() {
            return false;
        }
        for hwnd in found {
            show_window(hwnd);
        }
        true
    }

    pub fn restart(controller: &mut ScrcpyController, base_dir: &Path, cfg: &AppConfig) -> ToggleOutcome {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;

        // 结束现有 scrcpy.exe（含被隐藏的窗口），不弹黑框
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "scrcpy.exe"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .status();
        std::thread::sleep(Duration::from_millis(350));
        controller.hidden.clear();
        controller.last_launch = None;
        auto_launch(controller, base_dir, cfg)
    }

    pub fn toggle(controller: &mut ScrcpyController, base_dir: &Path, cfg: &AppConfig) -> ToggleOutcome {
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
            // 没有运行中的投屏窗口 → 按配置自动拉起 scrcpy，而不是只报「未找到」
            return auto_launch(controller, base_dir, cfg);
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


/// scrcpy 命令行参数的解析 / 重建状态，供 5 标签页设置窗口对齐 `--render-driver`、
/// `--video-bit-rate` 等参数使用（与 PowerShell 版参数顺序保持一致）。
#[derive(Debug, Clone, Default)]
pub struct ScrcpyArgsState {
    pub turn_screen_off: bool,
    pub stay_awake: bool,
    pub power_off_on_close: bool,
    pub always_on_top: bool,
    pub borderless: bool,
    pub fullscreen: bool,
    pub disable_screensaver: bool,
    pub show_touches: bool,
    pub no_audio: bool,
    pub audio_dup: bool,
    pub no_clipboard_autosync: bool,
    pub no_control: bool,
    pub no_mouse_hover: bool,
    pub no_power_on: bool,
    pub window_height: String,
    pub window_title: String,
    pub max_size: String,
    pub max_fps: String,
    pub video_bit_rate: String,
    pub render_driver: String,
    pub video_codec: String,
    pub audio_source: String,
    pub orientation: String,
    pub keyboard_mode: String,
    pub mouse_mode: String,
    pub shortcut_mod: String,
    pub extra_args: String,
}

fn tokenize_args(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    tokens.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            c => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        tokens.push(current);
    }
    tokens
}

impl ScrcpyArgsState {
    pub fn parse(input: &str) -> Self {
        let mut state = Self::default();
        let mut extra: Vec<String> = Vec::new();
        for token in tokenize_args(input) {
            let recognized = match token.as_str() {
                "--turn-screen-off" => { state.turn_screen_off = true; true }
                "--stay-awake" => { state.stay_awake = true; true }
                "--power-off-on-close" => { state.power_off_on_close = true; true }
                "--always-on-top" => { state.always_on_top = true; true }
                "--window-borderless" => { state.borderless = true; true }
                "--fullscreen" => { state.fullscreen = true; true }
                "--disable-screensaver" => { state.disable_screensaver = true; true }
                "--show-touches" => { state.show_touches = true; true }
                "--no-audio" => { state.no_audio = true; true }
                "--audio-dup" => { state.audio_dup = true; true }
                "--no-clipboard-autosync" => { state.no_clipboard_autosync = true; true }
                "--no-control" => { state.no_control = true; true }
                "--no-mouse-hover" => { state.no_mouse_hover = true; true }
                "--no-power-on" => { state.no_power_on = true; true }
                _ => false,
            };
            if recognized {
                continue;
            }
            let mut matched = true;
            if let Some(v) = token.strip_prefix("--window-height=") {
                state.window_height = v.to_string();
            } else if let Some(v) = token.strip_prefix("--window-title=") {
                state.window_title = v.to_string();
            } else if let Some(v) = token.strip_prefix("--max-size=") {
                state.max_size = v.to_string();
            } else if let Some(v) = token.strip_prefix("--max-fps=") {
                state.max_fps = v.to_string();
            } else if let Some(v) = token.strip_prefix("--video-bit-rate=") {
                state.video_bit_rate = v.to_string();
            } else if let Some(v) = token.strip_prefix("--render-driver=") {
                state.render_driver = v.to_string();
            } else if let Some(v) = token.strip_prefix("--video-codec=") {
                state.video_codec = v.to_string();
            } else if let Some(v) = token.strip_prefix("--audio-source=") {
                state.audio_source = v.to_string();
            } else if let Some(v) = token.strip_prefix("--display-orientation=") {
                state.orientation = v.to_string();
            } else if let Some(v) = token.strip_prefix("--keyboard=") {
                state.keyboard_mode = v.to_string();
            } else if let Some(v) = token.strip_prefix("--mouse=") {
                state.mouse_mode = v.to_string();
            } else if let Some(v) = token.strip_prefix("--shortcut-mod=") {
                state.shortcut_mod = v.to_string();
            } else {
                matched = false;
            }
            if !matched {
                if token.contains(' ') {
                    extra.push(format!("\"{}\"", token.replace('"', "")));
                } else {
                    extra.push(token);
                }
            }
        }
        state.extra_args = extra.join(" ").trim().to_string();
        state
    }

    pub fn to_args(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let flags = [
            (self.turn_screen_off, "--turn-screen-off"),
            (self.stay_awake, "--stay-awake"),
            (self.power_off_on_close, "--power-off-on-close"),
            (self.always_on_top, "--always-on-top"),
            (self.borderless, "--window-borderless"),
            (self.fullscreen, "--fullscreen"),
            (self.disable_screensaver, "--disable-screensaver"),
            (self.show_touches, "--show-touches"),
            (self.no_audio, "--no-audio"),
            (self.audio_dup, "--audio-dup"),
            (self.no_clipboard_autosync, "--no-clipboard-autosync"),
            (self.no_control, "--no-control"),
            (self.no_mouse_hover, "--no-mouse-hover"),
            (self.no_power_on, "--no-power-on"),
        ];
        for (enabled, flag) in flags {
            if enabled {
                parts.push(flag.to_string());
            }
        }

        fn push_number(parts: &mut Vec<String>, flag: &str, value: &str, min: u32, max_digits: usize) {
            let trimmed = value.trim();
            if !trimmed.is_empty() && trimmed.len() <= max_digits && trimmed.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(num) = trimmed.parse::<u32>() {
                    if num >= min {
                        parts.push(format!("{flag}={num}"));
                    }
                }
            }
        }

        push_number(&mut parts, "--window-height", &self.window_height, 200, 5);
        let title = self.window_title.trim().trim_matches('"').replace('"', "");
        if !title.is_empty() {
            parts.push(format!("--window-title=\"{title}\""));
        }
        push_number(&mut parts, "--max-size", &self.max_size, 1, 5);
        push_number(&mut parts, "--max-fps", &self.max_fps, 1, 4);

        fn push_value(parts: &mut Vec<String>, flag: &str, value: &str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                parts.push(format!("{flag}={trimmed}"));
            }
        }
        push_value(&mut parts, "--video-bit-rate", &self.video_bit_rate);
        push_value(&mut parts, "--render-driver", &self.render_driver);
        push_value(&mut parts, "--audio-source", &self.audio_source);
        push_value(&mut parts, "--video-codec", &self.video_codec);
        push_value(&mut parts, "--display-orientation", &self.orientation);
        push_value(&mut parts, "--keyboard", &self.keyboard_mode);
        push_value(&mut parts, "--mouse", &self.mouse_mode);
        push_value(&mut parts, "--shortcut-mod", &self.shortcut_mod);

        let extra = self.extra_args.trim();
        if !extra.is_empty() {
            parts.push(extra.to_string());
        }
        parts.join(" ")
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
    fn scrcpy_args_roundtrip_with_render_driver_and_bitrate() {
        let raw = "--turn-screen-off --stay-awake --no-audio --no-clipboard-autosync --window-height=1080 --video-bit-rate=15M --render-driver=angle --video-codec=h265 --window-title=\"My Phone\" --custom-flag";
        let state = ScrcpyArgsState::parse(raw);
        assert!(state.turn_screen_off);
        assert!(state.no_audio);
        assert_eq!(state.window_height, "1080");
        assert_eq!(state.video_bit_rate, "15M");
        assert_eq!(state.render_driver, "angle");
        assert_eq!(state.video_codec, "h265");
        assert_eq!(state.window_title, "My Phone");
        assert_eq!(state.extra_args, "--custom-flag");
        let rebuilt = state.to_args();
        let reparsed = ScrcpyArgsState::parse(&rebuilt);
        assert!(reparsed.turn_screen_off);
        assert_eq!(reparsed.render_driver, "angle");
        assert_eq!(reparsed.video_bit_rate, "15M");
        assert_eq!(reparsed.window_title, "My Phone");
        assert_eq!(reparsed.extra_args, "--custom-flag");
    }

    #[test]
    fn parse_ctrl_shift_f9() {
        let (mods, vk) = parse_hotkey("Ctrl+Shift+F9").unwrap();
        assert_eq!(mods, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT);
        assert_eq!(vk, 0x78);
    }
}
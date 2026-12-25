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
use std::collections::HashMap;
use std::path::Path;
use std::process::Child;
use std::sync::{Arc, Mutex};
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

/// `adb devices -l` 解析后的设备条目（供托盘「投屏指定设备 ▸」动态菜单使用）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub name: String,
    pub wireless: bool,
    pub is_primary: bool,
}

impl AdbDevice {
    pub fn display_label(&self) -> String {
        let kind = if self.wireless { "无线" } else { "USB" };
        if self.is_primary {
            format!("{} ({kind}) [主力机]", self.name)
        } else {
            format!("{} ({kind})", self.name)
        }
    }
}

/// 异步后台线程调用：执行 `adb devices -l` 返回当前在线设备列表。
pub fn list_adb_devices_with(
    adb_path: &str,
    scrcpy_exe_path: &str,
    base_dir: &Path,
    primary_serial: &str,
) -> Vec<AdbDevice> {
    #[cfg(windows)]
    {
        imp::list_adb_devices(adb_path, scrcpy_exe_path, base_dir, primary_serial)
    }
    #[cfg(not(windows))]
    {
        let _ = (adb_path, scrcpy_exe_path, base_dir, primary_serial);
        Vec::new()
    }
}

#[allow(dead_code)]
pub fn list_adb_devices(scrcpy_exe_path: &str, base_dir: &Path, primary_serial: &str) -> Vec<AdbDevice> {
    list_adb_devices_with("", scrcpy_exe_path, base_dir, primary_serial)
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

/// 单个由本程序拉起的 scrcpy 实例（按 serial 维护，互不干扰）
pub struct ScrcpyInstance {
    pub pid: u32,
    pub child: Arc<Mutex<Child>>,
    pub hidden: Vec<isize>,
    last_window_pos: Option<(i32, i32)>,
}

/// 管理 scrcpy 顶层窗口的显隐状态与多设备实例表（不结束外部已有投屏）。
#[derive(Default)]
pub struct ScrcpyController {
    /// 由本程序隐藏的窗口句柄（跨多台设备）
    hidden: Vec<isize>,
    /// 按 normalized serial 维护的托管子进程表
    instances: HashMap<String, ScrcpyInstance>,
    /// 最近一次自动拉起投屏的时间，避免窗口出现前的连按重复启动
    last_launch: Option<Instant>,
    /// 后台 stderr 监视线程报告：scrcpy 启动后 3 秒内非 0 退出
    launch_errors: Arc<Mutex<Vec<String>>>,
}

fn serial_key(serial: &str) -> String {
    let trimmed = serial.trim();
    if trimmed.is_empty() {
        "-".to_string()
    } else {
        trimmed.to_ascii_lowercase()
    }
}

impl ScrcpyInstance {
    fn alive(&self) -> bool {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        match child.try_wait() {
            Ok(Some(_)) => false,
            Ok(None) => true,
            Err(_) => false,
        }
    }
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

    /// 取出 scrcpy 冷启动早退的错误信息（主线程 poll_timer 消费并弹错误卡片）
    pub fn drain_launch_errors(&mut self) -> Vec<String> {
        let mut guard = self.launch_errors.lock().unwrap_or_else(|e| e.into_inner());
        let out = std::mem::take(&mut *guard);
        if !out.is_empty() {
            self.last_launch = None;
        }
        out
    }

    /// 针对指定 ADB 序列号启动/唤起投屏：多设备共存时不会杀掉其他 serial 的 scrcpy.exe；
    /// 若该 serial 已运行则仅将其窗口恢复/置顶。
    pub fn launch_serial(&mut self, base_dir: &Path, cfg: &AppConfig, serial: &str) -> ToggleOutcome {
        #[cfg(windows)]
        {
            imp::launch_serial(self, base_dir, cfg, serial)
        }
        #[cfg(not(windows))]
        {
            let _ = (self, base_dir, cfg, serial);
            ToggleOutcome::NotFound
        }
    }

    /// 重新启动投屏（结束本程序托管实例后按配置重新拉起；旧单实例语义）
    #[allow(dead_code)]
    pub fn restart(&mut self, base_dir: &Path, cfg: &AppConfig) -> ToggleOutcome {
        self.shutdown_all();
        #[cfg(windows)]
        {
            imp::auto_launch(self, base_dir, cfg)
        }
        #[cfg(not(windows))]
        {
            let _ = (self, base_dir, cfg);
            ToggleOutcome::NotFound
        }
    }

    /// 主程序退出/重启时统一清理所有由本程序拉起的 scrcpy 子进程。
    pub fn shutdown_all(&mut self) {
        let instances: Vec<ScrcpyInstance> = self.instances.drain().map(|(_, v)| v).collect();
        for inst in instances {
            let mut child = inst.child.lock().unwrap_or_else(|e| e.into_inner());
            let _ = child.kill();
            let _ = child.wait();
        }
        self.hidden.clear();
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

    /// 采集各托管 scrcpy 实例当前窗口位置，返回发生变化的 (serial_key, x, y)
    pub fn capture_window_positions(&mut self) -> Vec<(String, i32, i32)> {
        #[cfg(windows)]
        {
            let mut changed = Vec::new();
            for (key, inst) in self.instances.iter_mut() {
                if !inst.alive() {
                    continue;
                }
                if let Some((x, y)) = imp::first_window_pos(inst.pid) {
                    if inst.last_window_pos != Some((x, y)) {
                        inst.last_window_pos = Some((x, y));
                        changed.push((key.clone(), x, y));
                    }
                }
            }
            changed
        }
        #[cfg(not(windows))]
        {
            Vec::new()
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
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};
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

    struct PidWindowSearch {
        pid: u32,
        list: Vec<isize>,
    }

    unsafe extern "system" fn enum_pid_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut PidWindowSearch) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == search.pid && is_scrcpy_window(hwnd) {
            search.list.push(hwnd.0 as isize);
        }
        BOOL(1)
    }

    fn find_windows_for_pid(pid: u32) -> Vec<isize> {
        if pid == 0 {
            return Vec::new();
        }
        let mut search = PidWindowSearch {
            pid,
            list: Vec::new(),
        };
        let _ = unsafe {
            EnumWindows(
                Some(enum_pid_proc),
                LPARAM(&mut search as *mut PidWindowSearch as isize),
            )
        };
        search.list
    }

    fn position_on_screen(x: i32, y: i32) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
        };
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            vw > 0
                && vh > 0
                && x >= vx
                && x <= vx + vw - 120
                && y >= vy
                && y <= vy + vh - 80
        }
    }

    pub(super) fn first_window_pos(pid: u32) -> Option<(i32, i32)> {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

        let windows = find_windows_for_pid(pid);
        for hwnd_raw in windows {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    continue;
                }
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_ok() {
                    let w = rect.right - rect.left;
                    let h = rect.bottom - rect.top;
                    if w >= 120 && h >= 120 && rect.left > -10000 && rect.top > -10000 {
                        return Some((rect.left, rect.top));
                    }
                }
            }
        }
        None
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
        let configured = configured.trim().trim_matches('"').trim();
        if !configured.is_empty() {
            let direct = PathBuf::from(configured);
            if direct.is_file() {
                return Some(direct);
            }
            if direct.is_dir() && direct.join("scrcpy.exe").is_file() {
                return Some(direct.join("scrcpy.exe"));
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

    fn concise_scrcpy_error(raw: &str, code: Option<i32>) -> String {
        let lines: Vec<&str> = raw
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let key_lines: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|line| {
                let up = line.to_ascii_uppercase();
                up.contains("ERROR")
                    || up.contains("FATAL")
                    || up.contains("MULTIPLE")
                    || up.contains("FAILED")
                    || up.contains("CANNOT")
                    || up.contains("UNAUTHORIZED")
                    || up.contains("NOT FOUND")
            })
            .collect();
        let chosen = if !key_lines.is_empty() {
            key_lines
        } else {
            lines
        };
        let mut text = chosen
            .iter()
            .rev()
            .take(3)
            .rev()
            .copied()
            .collect::<Vec<_>>()
            .join(" | ");
        if text.chars().count() > 220 {
            text = text.chars().take(217).collect::<String>() + "...";
        }
        if text.is_empty() {
            format!(
                "scrcpy 启动后立即退出（退出码 {}），未输出 stderr 信息",
                code.map(|c| c.to_string()).unwrap_or_else(|| "未知".to_string())
            )
        } else {
            format!(
                "scrcpy 启动失败（退出码 {}）：{text}",
                code.map(|c| c.to_string()).unwrap_or_else(|| "未知".to_string())
            )
        }
    }

    fn spawn_scrcpy(
        exe: &Path,
        cfg: &AppConfig,
        launch_errors: Arc<Mutex<Vec<String>>>,
    ) -> Result<ScrcpyInstance, String> {
        use std::io::Read;

        // 1. ScrcpyArgs 按命令行规则拆成独立参数，逐项 arg（不把整串作为单个参数）
        let mut args = tokenize_args(&cfg.scrcpy_args);
        let serial = cfg.scrcpy_serial.trim();
        // 2. ScrcpySerial 非空且 ScrcpyArgs 尚无 -s/--serial/-d/-e 时，追加两个独立参数 ["-s", serial]
        if !serial.is_empty() && !has_device_selector(&args) {
            let mut prefixed = vec!["-s".to_string(), serial.to_string()];
            prefixed.extend(args);
            args = prefixed;
        }
        // 1.5 按设备恢复上次窗口位置（用户未在 ScrcpyArgs 中手写 --window-x/--window-y 时）
        if let Some(pos) = cfg.scrcpy_window_positions.get(&serial_key(serial)) {
            let has_x = args.iter().any(|a| a == "--window-x" || a.starts_with("--window-x="));
            let has_y = args.iter().any(|a| a == "--window-y" || a.starts_with("--window-y="));
            if !has_x && !has_y && position_on_screen(pos.x, pos.y) {
                args.push(format!("--window-x={}", pos.x));
                args.push(format!("--window-y={}", pos.y));
            }
        }

        let mut cmd = Command::new(exe);
        cmd.args(&args);
        // 3. 工作目录设为 scrcpy.exe 所在目录，确保同目录 scrcpy-server 与 .dll 可被加载
        if let Some(parent) = exe.parent().filter(|p| !p.as_os_str().is_empty()) {
            cmd.current_dir(parent);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 scrcpy 失败（{}）：{e}", exe.display()))?;
        let pid = child.id();

        // 4. 捕获 stderr（持续排空避免管道阻塞）；3 秒内非 0 退出立即上报错误
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let stderr_pipe = child.stderr.take();
        let buf_reader = Arc::clone(&stderr_buf);
        let _ = std::thread::Builder::new()
            .name("scrcpy-stderr".to_string())
            .spawn(move || {
                if let Some(mut pipe) = stderr_pipe {
                    let mut chunk = [0u8; 1024];
                    let mut raw = String::new();
                    loop {
                        match pipe.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(n) => {
                                raw.push_str(&String::from_utf8_lossy(&chunk[..n]));
                                if let Ok(mut guard) = buf_reader.lock() {
                                    *guard = raw.clone();
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
            });
        let child_handle = Arc::new(Mutex::new(child));
        let watch_child = Arc::clone(&child_handle);
        let _ = std::thread::Builder::new()
            .name("scrcpy-watch".to_string())
            .spawn(move || {
                let started = Instant::now();
                loop {
                    let status = {
                        let mut child = watch_child.lock().unwrap_or_else(|e| e.into_inner());
                        child.try_wait().ok().flatten()
                    };
                    match status {
                        Some(status) => {
                            if started.elapsed() <= Duration::from_secs(3) && !status.success() {
                                std::thread::sleep(Duration::from_millis(80));
                                let raw = stderr_buf
                                    .lock()
                                    .map(|guard| guard.clone())
                                    .unwrap_or_default();
                                let detail = concise_scrcpy_error(&raw, status.code());
                                if let Ok(mut queue) = launch_errors.lock() {
                                    queue.push(detail);
                                }
                            }
                            break;
                        }
                        None => {
                            if started.elapsed() > Duration::from_secs(3) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            });
        Ok(ScrcpyInstance {
            pid,
            child: child_handle,
            hidden: Vec::new(),
            last_window_pos: None,
        })
    }

    pub fn auto_launch(
        controller: &mut ScrcpyController,
        base_dir: &Path,
        cfg: &AppConfig,
    ) -> ToggleOutcome {
        let key = serial_key(&cfg.scrcpy_serial);
        let live_instance = controller
            .instances
            .get(&key)
            .map(|inst| inst.alive())
            .unwrap_or(false);
        // 仅当同一实例仍在启动中（窗口尚未出现）时防抖；关闭投屏后立刻点托盘仍可重新冷启动
        if live_instance
            && controller
                .last_launch
                .map(|at| at.elapsed() < Duration::from_millis(1200))
                .unwrap_or(false)
        {
            return ToggleOutcome::Launching(String::new());
        }
        if let Some(inst) = controller.instances.get(&key) {
            if inst.alive() {
                let windows = find_windows_for_pid(inst.pid);
                for hwnd in &windows {
                    show_window(*hwnd);
                }
                if !windows.is_empty() {
                    return ToggleOutcome::Shown;
                }
            }
        }
        controller.instances.remove(&key);
        // 多设备共存优先：无论 AllowMultiScrcpy 历史取值如何，都不结束其他 serial 的 scrcpy.exe
        // （该配置仅保留兼容旧配置字段，实际启动始终按设备并存，避免误杀另一台投屏）
        let _ = cfg.allow_multi_scrcpy;
        let Some(exe) = resolve_scrcpy_exe(base_dir, &cfg.scrcpy_exe_path) else {
            return ToggleOutcome::NotFound;
        };
        match spawn_scrcpy(&exe, cfg, Arc::clone(&controller.launch_errors)) {
            Ok(instance) => {
                controller.last_launch = Some(Instant::now());
                controller.instances.insert(key, instance);
                ToggleOutcome::Launching(exe.display().to_string())
            }
            Err(err) => {
                controller.last_launch = None;
                ToggleOutcome::LaunchFailed(err)
            }
        }
    }

    /// 针对指定 serial 启动/唤起投屏；多设备共存时不杀掉其他设备实例
    pub fn launch_serial(
        controller: &mut ScrcpyController,
        base_dir: &Path,
        cfg: &AppConfig,
        serial: &str,
    ) -> ToggleOutcome {
        let serial = serial.trim();
        let key = serial_key(serial);
        if let Some(inst) = controller.instances.get_mut(&key) {
            if inst.alive() {
                let pid = inst.pid;
                let windows = find_windows_for_pid(pid);
                if windows.is_empty() {
                    // 进程仍在启动阶段（窗口尚未创建）：不阻塞 UI 线程，直接提示启动中
                    return ToggleOutcome::Launching(String::new());
                }
                for hwnd in &windows {
                    inst.hidden.retain(|h| *h != *hwnd);
                    controller.hidden.retain(|h| *h != *hwnd);
                    show_window(*hwnd);
                }
                return ToggleOutcome::Shown;
            }
        }
        controller.instances.remove(&key);
        // 多设备共存优先：启动新 serial 时不结束任何其他 serial 实例，也不清空其他设备的显隐状态
        let _ = cfg.allow_multi_scrcpy;

        let mut target = cfg.clone();
        target.scrcpy_serial = serial.to_string();
        let Some(exe) = resolve_scrcpy_exe(base_dir, &target.scrcpy_exe_path) else {
            return ToggleOutcome::NotFound;
        };
        match spawn_scrcpy(&exe, &target, Arc::clone(&controller.launch_errors)) {
            Ok(instance) => {
                controller.last_launch = Some(Instant::now());
                controller.instances.insert(key, instance);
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

    fn kill_scrcpy_processes() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "scrcpy.exe"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .status();
    }

    #[allow(dead_code)]
    pub fn restart(controller: &mut ScrcpyController, base_dir: &Path, cfg: &AppConfig) -> ToggleOutcome {
        // 结束现有 scrcpy.exe（含被隐藏的窗口），不弹黑框；随后按新配置/指定序列号重新拉起
        kill_scrcpy_processes();
        std::thread::sleep(Duration::from_millis(350));
        controller.hidden.clear();
        controller.instances.clear();
        controller.last_launch = None;
        auto_launch(controller, base_dir, cfg)
    }

    fn resolve_adb_exe(adb_path: &str, scrcpy_exe_path: &str, base_dir: &Path) -> Option<PathBuf> {
        let configured = adb_path.trim().trim_matches('"').trim();
        if !configured.is_empty() {
            let direct = PathBuf::from(configured);
            if direct.is_file() {
                return Some(direct);
            }
            if direct.is_dir() && direct.join("adb.exe").is_file() {
                return Some(direct.join("adb.exe"));
            }
            if !direct.is_absolute() {
                let rel = base_dir.join(configured);
                if rel.is_file() {
                    return Some(rel);
                }
            }
        }
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(scrcpy) = resolve_scrcpy_exe(base_dir, scrcpy_exe_path) {
            if let Some(parent) = scrcpy.parent() {
                candidates.push(parent.join("adb.exe"));
            }
        }
        candidates.push(base_dir.join("scrcpy").join("adb.exe"));
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                candidates.push(dir.join("adb.exe"));
            }
        }
        candidates.push(PathBuf::from(r"D:\MD3Notify\scrcpy\adb.exe"));
        candidates.into_iter().find(|p| p.is_file())
    }

    pub fn list_adb_devices(
        adb_path: &str,
        scrcpy_exe_path: &str,
        base_dir: &Path,
        primary_serial: &str,
    ) -> Vec<AdbDevice> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let Some(adb) = resolve_adb_exe(adb_path, scrcpy_exe_path, base_dir) else {
            return Vec::new();
        };
        let mut cmd = Command::new(&adb);
        cmd.args(["devices", "-l"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let Ok(output) = cmd.output() else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stdout);
        parse_adb_devices(&text, primary_serial)
    }

    fn parse_adb_devices(output: &str, primary_serial: &str) -> Vec<AdbDevice> {
        let primary = primary_serial.trim();
        let mut devices = Vec::new();
        for raw in output.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with("List of devices") || line.starts_with('*') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(serial) = parts.next() else {
                continue;
            };
            let Some(state) = parts.next() else {
                continue;
            };
            if state != "device" {
                continue;
            }
            let mut name: Option<String> = None;
            for token in parts {
                if let Some(value) = token.strip_prefix("model:") {
                    let pretty = value.replace('_', " ");
                    if !pretty.trim().is_empty() {
                        name = Some(pretty.trim().to_string());
                    }
                }
            }
            let wireless = serial.starts_with("adb-")
                || serial.contains(':')
                || serial.contains("._adb-tls-connect");
            devices.push(AdbDevice {
                serial: serial.to_string(),
                name: name.unwrap_or_else(|| serial.to_string()),
                wireless,
                is_primary: !primary.is_empty() && serial.eq_ignore_ascii_case(primary),
            });
        }
        // 主力机排最前，其余保持 adb 输出顺序
        devices.sort_by_key(|d| if d.is_primary { 0 } else { 1 });
        devices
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
    #[cfg(test)]
    mod adb_tests {
        use super::*;

        #[test]
        fn parses_adb_devices_with_model_and_transport() {
            let raw = "* daemon started successfully\nList of devices attached\n5d501a02               device product:beryllium model:Mi_MIX_2 device:beryllium transport_id:1\nadb-5d501a02-gByyfj._adb-tls-connect._tcp device product:x model:KB2000 transport_id:2\n";
            let list = parse_adb_devices(raw, "adb-5d501a02-gByyfj._adb-tls-connect._tcp");
            assert_eq!(list.len(), 2);
            assert!(list[0].is_primary);
            assert!(list[0].wireless);
            assert_eq!(list[0].display_label(), "KB2000 (无线) [主力机]");
            assert_eq!(list[1].display_label(), "Mi MIX 2 (USB)");
        }
    }
}


/// scrcpy 命令行参数的解析 / 重建状态，供 5 标签页设置窗口对齐 `--render-driver`、
/// `--video-bit-rate` 等参数使用（与 PowerShell 版参数顺序保持一致）。
#[derive(Debug, Clone, Default)]
pub struct ScrcpyArgsState {
    pub turn_screen_off: bool,
    pub keep_active: bool,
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
    pub screen_off_timeout: String,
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
                "--keep-active" => { state.keep_active = true; true }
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
            } else if let Some(v) = token.strip_prefix("--screen-off-timeout=") {
                state.screen_off_timeout = v.to_string();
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
            (self.keep_active, "--keep-active"),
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
        push_number(&mut parts, "--screen-off-timeout", &self.screen_off_timeout, 1, 6);
        // 允许纯空格标题（用于隐藏标题栏文字）：仅去除外层引号，不 trim 内部空格
        let title = self.window_title.trim_matches('"').replace('"', "");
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
    fn keep_active_flag_roundtrip() {
        let state = ScrcpyArgsState::parse("--turn-screen-off --keep-active --stay-awake --no-audio");
        assert!(state.turn_screen_off);
        assert!(state.keep_active);
        assert!(state.stay_awake);
        let rebuilt = state.to_args();
        assert!(rebuilt.contains("--keep-active"));
        assert!(ScrcpyArgsState::parse(&rebuilt).keep_active);
        assert!(!ScrcpyArgsState::default().to_args().contains("--keep-active"));
    }

    #[test]
    fn screen_off_timeout_roundtrip() {
        let state = ScrcpyArgsState::parse("--stay-awake --screen-off-timeout=1800 --no-audio");
        assert_eq!(state.screen_off_timeout, "1800");
        assert!(state.to_args().contains("--screen-off-timeout=1800"));
        let empty = ScrcpyArgsState::parse("--stay-awake --stay-awake");
        assert!(empty.screen_off_timeout.is_empty());
        assert!(!empty.to_args().contains("--screen-off-timeout"));
    }

    #[test]
    fn window_title_spaces_preserved() {
        let state = ScrcpyArgsState { window_title: "   ".to_string(), ..Default::default() };
        let rebuilt = state.to_args();
        assert_eq!(rebuilt, "--window-title=\"   \"");
        let parsed = ScrcpyArgsState::parse(&rebuilt);
        assert_eq!(parsed.window_title, "   ");
    }

    #[test]
    fn parse_ctrl_shift_f9() {
        let (mods, vk) = parse_hotkey("Ctrl+Shift+F9").unwrap();
        assert_eq!(mods, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT);
        assert_eq!(vk, 0x78);
    }
}
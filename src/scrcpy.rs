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

/// 托盘图标三态：未投屏（蓝）/ 投屏中且窗口可见（黄）/ 投屏中且被隐藏（红）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrayMirrorState {
    #[default]
    Inactive,
    Active,
    Hidden,
}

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

    /// 当前是否处于「已隐藏」状态（保留给旧逻辑/诊断使用）
    #[allow(dead_code)]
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

    /// 计算托盘图标状态（主线程 poll_timer 周期同步，外部手动开关 scrcpy 也能正确联动）：
    /// - 被本程序隐藏的 scrcpy 窗口仍存活 → Hidden（红）
    /// - 未隐藏且存在可见 scrcpy 顶层窗口（含外部启动）→ Active（黄）
    /// - 否则 → Inactive（蓝）
    pub fn tray_state(&mut self) -> TrayMirrorState {
        #[cfg(windows)]
        {
            self.hidden.retain(|h| is_window_alive(*h));
            if !self.hidden.is_empty() {
                return TrayMirrorState::Hidden;
            }
            if imp::has_visible_scrcpy_window() {
                TrayMirrorState::Active
            } else {
                TrayMirrorState::Inactive
            }
        }
        #[cfg(not(windows))]
        {
            TrayMirrorState::Inactive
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
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetClassNameW, GetSystemMetrics,
        GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        IsWindow, IsWindowVisible, IsZoomed, SetForegroundWindow, SetWindowPos, ShowWindow,
        SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYCAPTION, SM_CYSIZEFRAME, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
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
        // 先按窗口类名过滤：scrcpy 由 SDL 创建顶层窗口（SDL_app / SDL3 等），
        // 仅对极少数 SDL 窗口才 OpenProcess 查询 exe 名，避免每 250ms 对系统全部标题窗口
        // 执行 OpenProcess+QueryFullProcessImageNameW 导致后台 CPU 抖动与开窗卡顿。
        let class = window_class(hwnd);
        let is_sdl_app = class.eq_ignore_ascii_case("SDL_app");
        let is_sdl_class = is_sdl_app
            || class
                .as_bytes()
                .get(..3)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"sdl"));
        if !is_sdl_class {
            return false;
        }
        if let Some(exe) = process_exe_name(hwnd) {
            if exe.eq_ignore_ascii_case("scrcpy.exe") {
                return true;
            }
        }
        // 兜底：scrcpy 2.x 基于 SDL2，类名 SDL_app；仅在标题含 scrcpy 时命中
        is_sdl_app && {
            let title = window_text(hwnd);
            !title.is_empty() && title.to_ascii_lowercase().contains("scrcpy")
        }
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

    /// 是否存在可见的 scrcpy 顶层窗口（用于投屏中黄色托盘图标）
    pub(super) fn has_visible_scrcpy_window() -> bool {
        struct VisibleScan {
            found: bool,
        }
        unsafe extern "system" fn enum_visible_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let scan = unsafe { &mut *(lparam.0 as *mut VisibleScan) };
            if unsafe { IsWindowVisible(hwnd) }.as_bool() && is_scrcpy_window(hwnd) {
                scan.found = true;
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut scan = VisibleScan { found: false };
        let _ = unsafe {
            EnumWindows(
                Some(enum_visible_proc),
                LPARAM(&mut scan as *mut VisibleScan as isize),
            )
        };
        scan.found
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

    fn work_area_for_point(x: i32, y: i32) -> Option<(i32, i32, i32, i32)> {
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let r = info.rcWork;
                Some((r.left, r.top, r.right, r.bottom))
            } else {
                None
            }
        }
    }

    /// 普通窗口外框偏移（标题栏 + 可调边框）；无边框窗口为 0。
    fn scrcpy_frame_metrics(borderless: bool) -> (i32, i32) {
        if borderless {
            return (0, 0);
        }
        unsafe {
            let frame_x =
                (GetSystemMetrics(SM_CXSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER)).max(0);
            let frame_y = (GetSystemMetrics(SM_CYCAPTION)
                + GetSystemMetrics(SM_CYSIZEFRAME)
                + GetSystemMetrics(SM_CXPADDEDBORDER))
            .max(0);
            (frame_x, frame_y)
        }
    }

    /// 将保存的窗口位置夹紧到对应显示器工作区内部，保证标题栏与关闭按钮不会跑到屏幕外。
    /// 注意：scrcpy 的 `--window-x/--window-y` 与 SDL_GetWindowPosition 使用「客户区左上角」坐标，
    /// 不是 GetWindowRect 的外框坐标；旧版本保存的外框坐标此处也会被安全夹紧并很快迁移为新坐标。
    fn normalize_saved_position(x: i32, y: i32, borderless: bool) -> Option<(i32, i32)> {
        let (wl, wt, wr, wb) =
            work_area_for_point(x, y).or_else(|| work_area_for_point(0, 0))?;
        let (frame_x, frame_y) = scrcpy_frame_metrics(borderless);
        let min_x = wl + frame_x + 4;
        let max_x = (wr - 180).max(min_x);
        let min_y = wt + frame_y + 4;
        let max_y = (wb - 100).max(min_y);
        Some((x.clamp(min_x, max_x), y.clamp(min_y, max_y)))
    }

    /// 返回 scrcpy 窗口的「客户区左上角」屏幕坐标（与 SDL / --window-x/y 语义一致）。
    /// 同时跳过隐藏/最小化/最大化/全屏窗口；若标题栏或关闭按钮被屏幕遮挡，自动平移（必要时按比例缩小）到工作区内。
    pub(super) fn first_window_pos(pid: u32) -> Option<(i32, i32)> {
        let windows = find_windows_for_pid(pid);
        for hwnd_raw in windows {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            unsafe {
                if IsIconic(hwnd).as_bool()
                    || IsZoomed(hwnd).as_bool()
                    || !IsWindowVisible(hwnd).as_bool()
                {
                    continue;
                }
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_err() {
                    continue;
                }
                let mut w = rect.right - rect.left;
                let mut h = rect.bottom - rect.top;
                if w < 120 || h < 120 || rect.left <= -10000 || rect.top <= -10000 {
                    continue;
                }
                let probe_x = rect.left + w / 2;
                let probe_y = rect.top + 12.min(h / 2);
                let (wl, wt, wr, wb) =
                    work_area_for_point(probe_x, probe_y).unwrap_or((0, 0, 1920, 1040));
                // 全屏窗口不参与记忆/夹紧，避免把全屏尺寸保存成普通窗口或强行缩小
                if w >= (wr - wl - 8) && rect.left <= wl + 8 && rect.right >= wr - 8 {
                    continue;
                }
                let mut nx = rect.left;
                let mut ny = rect.top;
                let mut nw = w;
                let mut nh = h;
                let mut needs_move = false;
                let max_w = (wr - wl - 8).max(200);
                if nw > max_w {
                    let ratio = max_w as f32 / nw as f32;
                    nw = max_w;
                    nh = ((h as f32 * ratio).round() as i32).max(200);
                    nx = wl + 4;
                    ny = wt + 4;
                    needs_move = true;
                }
                if ny < wt + 2 {
                    ny = wt + 4;
                    needs_move = true;
                } else if ny > wb - 48 {
                    ny = (wb - 120).max(wt + 4);
                    needs_move = true;
                }
                if nx + nw > wr - 4 {
                    nx = (wr - nw - 4).max(wl + 4);
                    needs_move = true;
                }
                if nx < wl + 4 {
                    nx = wl + 4;
                    needs_move = true;
                }
                if needs_move {
                    let flags = if nw != w || nh != h {
                        SWP_NOZORDER | SWP_NOACTIVATE
                    } else {
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
                    };
                    let _ = SetWindowPos(hwnd, None, nx, ny, nw, nh, flags);
                    if GetWindowRect(hwnd, &mut rect).is_err() {
                        continue;
                    }
                    w = rect.right - rect.left;
                    h = rect.bottom - rect.top;
                    if w < 120 || h < 120 {
                        continue;
                    }
                }
                let mut pt = POINT { x: 0, y: 0 };
                if ClientToScreen(hwnd, &mut pt).as_bool() {
                    return Some((pt.x, pt.y));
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
        // 1.5 按设备恢复上次窗口位置（用户未在 ScrcpyArgs 中手写 --window-x/--window-y 时）。
        // 保存值为 SDL 客户区坐标；启动前夹紧到显示器工作区，避免旧版外框坐标或分辨率变化导致标题栏出屏。
        if let Some(pos) = cfg.scrcpy_window_positions.get(&serial_key(serial)) {
            let has_x = args.iter().any(|a| a == "--window-x" || a.starts_with("--window-x="));
            let has_y = args.iter().any(|a| a == "--window-y" || a.starts_with("--window-y="));
            let borderless = args
                .iter()
                .any(|a| a == "--window-borderless" || a.starts_with("--window-borderless="));
            if !has_x && !has_y {
                if let Some((nx, ny)) = normalize_saved_position(pos.x, pos.y, borderless) {
                    args.push(format!("--window-x={nx}"));
                    args.push(format!("--window-y={ny}"));
                }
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


/// scrcpy 5.2 命令行参数的解析 / 重建状态，供设置窗口「画质与控制」等分组使用。
/// 覆盖视频编码（含固定码率 CBR `--video-codec-options=bitrate-mode=2`）、音频、窗口、输入、
/// 虚拟显示、录制、相机与连接进阶选项；未识别的参数原样保留在 `extra_args`。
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
    /// 固定码率 CBR：写入 `--video-codec-options=bitrate-mode=2`（安卓 MediaCodec CBR 模式）
    pub cbr: bool,
    pub new_display_enabled: bool,
    pub no_video: bool,
    pub no_audio_playback: bool,
    pub no_video_playback: bool,
    pub no_playback: bool,
    pub no_window: bool,
    pub no_downsize_on_error: bool,
    pub ignore_video_encoder_constraints: bool,
    pub no_mipmaps: bool,
    pub no_window_aspect_ratio_lock: bool,
    pub print_fps: bool,
    pub no_cleanup: bool,
    pub no_terminal_title: bool,
    pub no_vd_destroy_content: bool,
    pub no_vd_system_decorations: bool,
    pub vd_desktop_mode: bool,
    pub flex_display: bool,
    pub select_usb: bool,
    pub select_tcpip: bool,
    pub otg: bool,
    pub force_adb_forward: bool,
    pub kill_adb_on_close: bool,
    pub legacy_paste: bool,
    pub prefer_text: bool,
    pub raw_key_events: bool,
    pub no_key_repeat: bool,
    pub require_audio: bool,
    pub camera_torch: bool,
    pub camera_high_speed: bool,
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
    pub video_codec_options: String,
    pub video_encoder: String,
    pub hwdec: String,
    pub render_fit: String,
    pub video_source: String,
    pub min_size_alignment: String,
    pub video_buffer: String,
    pub crop: String,
    pub angle: String,
    pub capture_orientation: String,
    pub display_id: String,
    pub display_ime_policy: String,
    pub background_color: String,
    pub window_width: String,
    pub new_display_spec: String,
    pub vd_name: String,
    pub audio_bit_rate: String,
    pub audio_codec: String,
    pub audio_encoder: String,
    pub audio_codec_options: String,
    pub audio_buffer: String,
    pub audio_output_buffer: String,
    pub gamepad_mode: String,
    pub mouse_bind: String,
    pub start_app: String,
    pub push_target: String,
    pub port: String,
    pub tunnel_host: String,
    pub tunnel_port: String,
    pub verbosity: String,
    pub pause_on_exit: String,
    pub time_limit: String,
    pub tcpip: String,
    pub record_path: String,
    pub record_format: String,
    pub record_orientation: String,
    pub camera_id: String,
    pub camera_facing: String,
    pub camera_size: String,
    pub camera_fps: String,
    pub camera_ar: String,
    pub camera_zoom: String,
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

/// 取出 `--flag=value` 或 `--flag value` 的参数值（同时消费下一个 token）。
fn take_arg_value(tokens: &[String], idx: &mut usize, flag: &str) -> Option<String> {
    let token = &tokens[*idx];
    if let Some(rest) = token.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
        return Some(rest.to_string());
    }
    if token == flag {
        if *idx + 1 < tokens.len() {
            *idx += 1;
            return Some(tokens[*idx].clone());
        }
        return Some(String::new());
    }
    None
}

fn is_bitrate_mode_entry(entry: &str) -> bool {
    entry
        .split(['=', ':'])
        .next()
        .map(|k| k.trim() == "bitrate-mode")
        .unwrap_or(false)
}

fn bitrate_mode_value(entry: &str) -> Option<&str> {
    entry.rsplit('=').next().map(str::trim)
}

impl ScrcpyArgsState {
    pub fn parse(input: &str) -> Self {
        let mut state = Self::default();
        let mut extra: Vec<String> = Vec::new();
        let tokens = tokenize_args(input);
        let mut i = 0usize;
        while i < tokens.len() {
            let token = tokens[i].clone();
            // 1) 布尔开关（精确匹配）
            let mut matched = true;
            match token.as_str() {
                "--turn-screen-off" => state.turn_screen_off = true,
                "--keep-active" => state.keep_active = true,
                "--stay-awake" => state.stay_awake = true,
                "--power-off-on-close" => state.power_off_on_close = true,
                "--always-on-top" => state.always_on_top = true,
                "--window-borderless" => state.borderless = true,
                "--fullscreen" => state.fullscreen = true,
                "--disable-screensaver" => state.disable_screensaver = true,
                "--show-touches" => state.show_touches = true,
                "--no-audio" => state.no_audio = true,
                "--audio-dup" => state.audio_dup = true,
                "--no-clipboard-autosync" => state.no_clipboard_autosync = true,
                "--no-control" => state.no_control = true,
                "--no-mouse-hover" => state.no_mouse_hover = true,
                "--no-power-on" => state.no_power_on = true,
                "--no-video" => state.no_video = true,
                "--no-audio-playback" => state.no_audio_playback = true,
                "--no-video-playback" => state.no_video_playback = true,
                "--no-playback" => state.no_playback = true,
                "--no-window" => state.no_window = true,
                "--no-downsize-on-error" => state.no_downsize_on_error = true,
                "--ignore-video-encoder-constraints" => state.ignore_video_encoder_constraints = true,
                "--no-mipmaps" => state.no_mipmaps = true,
                "--no-window-aspect-ratio-lock" => state.no_window_aspect_ratio_lock = true,
                "--print-fps" => state.print_fps = true,
                "--no-cleanup" => state.no_cleanup = true,
                "--no-terminal-title" => state.no_terminal_title = true,
                "--no-vd-destroy-content" => state.no_vd_destroy_content = true,
                "--no-vd-system-decorations" => state.no_vd_system_decorations = true,
                "--vd-desktop-mode" => state.vd_desktop_mode = true,
                "--flex-display" => state.flex_display = true,
                "--select-usb" => state.select_usb = true,
                "--select-tcpip" => state.select_tcpip = true,
                "--otg" => state.otg = true,
                "--force-adb-forward" => state.force_adb_forward = true,
                "--kill-adb-on-close" => state.kill_adb_on_close = true,
                "--legacy-paste" => state.legacy_paste = true,
                "--prefer-text" => state.prefer_text = true,
                "--raw-key-events" => state.raw_key_events = true,
                "--no-key-repeat" => state.no_key_repeat = true,
                "--require-audio" => state.require_audio = true,
                "--camera-torch" => state.camera_torch = true,
                "--camera-high-speed" => state.camera_high_speed = true,
                _ => matched = false,
            }
            if matched {
                i += 1;
                continue;
            }
            // 2) 特殊参数：固定码率 / 视频 codec 选项
            if let Some(v) = take_arg_value(&tokens, &mut i, "--video-codec-options") {
                let mut remaining: Vec<String> = Vec::new();
                for entry in v.split(',').map(str::trim).filter(|e| !e.is_empty()) {
                    if is_bitrate_mode_entry(entry) {
                        state.cbr = bitrate_mode_value(entry) == Some("2");
                    } else {
                        remaining.push(entry.to_string());
                    }
                }
                state.video_codec_options = remaining.join(",");
                i += 1;
                continue;
            }
            // 3) --new-display[=规格]
            if token == "--new-display" {
                state.new_display_enabled = true;
                state.new_display_spec.clear();
                i += 1;
                continue;
            }
            if let Some(v) = token.strip_prefix("--new-display=") {
                state.new_display_enabled = true;
                state.new_display_spec = v.to_string();
                i += 1;
                continue;
            }
            // 4) --pause-on-exit[=mode] / --tcpip[=addr]
            if token == "--pause-on-exit" {
                state.pause_on_exit = "true".to_string();
                i += 1;
                continue;
            }
            if let Some(v) = token.strip_prefix("--pause-on-exit=") {
                state.pause_on_exit = v.to_string();
                i += 1;
                continue;
            }
            if token == "--tcpip" {
                state.tcpip = "auto".to_string();
                i += 1;
                continue;
            }
            if let Some(v) = token.strip_prefix("--tcpip=") {
                state.tcpip = v.to_string();
                i += 1;
                continue;
            }
            // 5) 其余带值参数（--flag=value 或 --flag value）
            let mut matched = false;
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--window-height") {
                    if !v.trim().is_empty() {
                        state.window_height = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--screen-off-timeout") {
                    if !v.trim().is_empty() {
                        state.screen_off_timeout = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--window-title") {
                    state.window_title = v;
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--max-size") {
                    if !v.trim().is_empty() {
                        state.max_size = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--max-fps") {
                    if !v.trim().is_empty() {
                        state.max_fps = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--video-bit-rate") {
                    if !v.trim().is_empty() {
                        state.video_bit_rate = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--render-driver") {
                    if !v.trim().is_empty() {
                        state.render_driver = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--video-codec") {
                    if !v.trim().is_empty() {
                        state.video_codec = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--audio-source") {
                    if !v.trim().is_empty() {
                        state.audio_source = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--display-orientation") {
                    if !v.trim().is_empty() {
                        state.orientation = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--keyboard") {
                    if !v.trim().is_empty() {
                        state.keyboard_mode = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--mouse") {
                    if !v.trim().is_empty() {
                        state.mouse_mode = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--shortcut-mod") {
                    if !v.trim().is_empty() {
                        state.shortcut_mod = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--video-codec-options") {
                    if !v.trim().is_empty() {
                        state.video_codec_options = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--video-encoder") {
                    if !v.trim().is_empty() {
                        state.video_encoder = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--hwdec") {
                    if !v.trim().is_empty() {
                        state.hwdec = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--render-fit") {
                    if !v.trim().is_empty() {
                        state.render_fit = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--video-source") {
                    if !v.trim().is_empty() {
                        state.video_source = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--min-size-alignment") {
                    if !v.trim().is_empty() {
                        state.min_size_alignment = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--video-buffer") {
                    if !v.trim().is_empty() {
                        state.video_buffer = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--crop") {
                    if !v.trim().is_empty() {
                        state.crop = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--angle") {
                    if !v.trim().is_empty() {
                        state.angle = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--capture-orientation") {
                    if !v.trim().is_empty() {
                        state.capture_orientation = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--display-id") {
                    if !v.trim().is_empty() {
                        state.display_id = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--display-ime-policy") {
                    if !v.trim().is_empty() {
                        state.display_ime_policy = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--background-color") {
                    if !v.trim().is_empty() {
                        state.background_color = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--window-width") {
                    if !v.trim().is_empty() {
                        state.window_width = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--vd-name") {
                    if !v.trim().is_empty() {
                        state.vd_name = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--audio-bit-rate") {
                    if !v.trim().is_empty() {
                        state.audio_bit_rate = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--audio-codec") {
                    if !v.trim().is_empty() {
                        state.audio_codec = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--audio-encoder") {
                    if !v.trim().is_empty() {
                        state.audio_encoder = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--audio-codec-options") {
                    if !v.trim().is_empty() {
                        state.audio_codec_options = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--audio-buffer") {
                    if !v.trim().is_empty() {
                        state.audio_buffer = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--audio-output-buffer") {
                    if !v.trim().is_empty() {
                        state.audio_output_buffer = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--gamepad") {
                    if !v.trim().is_empty() {
                        state.gamepad_mode = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--mouse-bind") {
                    if !v.trim().is_empty() {
                        state.mouse_bind = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--start-app") {
                    if !v.trim().is_empty() {
                        state.start_app = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--push-target") {
                    if !v.trim().is_empty() {
                        state.push_target = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--port") {
                    if !v.trim().is_empty() {
                        state.port = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--tunnel-host") {
                    if !v.trim().is_empty() {
                        state.tunnel_host = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--tunnel-port") {
                    if !v.trim().is_empty() {
                        state.tunnel_port = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--verbosity") {
                    if !v.trim().is_empty() {
                        state.verbosity = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--time-limit") {
                    if !v.trim().is_empty() {
                        state.time_limit = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--record") {
                    if !v.trim().is_empty() {
                        state.record_path = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--record-format") {
                    if !v.trim().is_empty() {
                        state.record_format = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--record-orientation") {
                    if !v.trim().is_empty() {
                        state.record_orientation = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--camera-id") {
                    if !v.trim().is_empty() {
                        state.camera_id = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--camera-facing") {
                    if !v.trim().is_empty() {
                        state.camera_facing = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--camera-size") {
                    if !v.trim().is_empty() {
                        state.camera_size = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--camera-fps") {
                    if !v.trim().is_empty() {
                        state.camera_fps = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--camera-ar") {
                    if !v.trim().is_empty() {
                        state.camera_ar = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if let Some(v) = take_arg_value(&tokens, &mut i, "--camera-zoom") {
                    if !v.trim().is_empty() {
                        state.camera_zoom = v.trim().to_string();
                    }
                    matched = true;
                }
            }
            if !matched {
                if token.contains(' ') {
                    extra.push(format!("\"{}\"", token.replace('"', "")));
                } else {
                    extra.push(token);
                }
            }
            i += 1;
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
            (self.no_video, "--no-video"),
            (self.no_audio_playback, "--no-audio-playback"),
            (self.no_video_playback, "--no-video-playback"),
            (self.no_playback, "--no-playback"),
            (self.no_window, "--no-window"),
            (self.no_downsize_on_error, "--no-downsize-on-error"),
            (self.ignore_video_encoder_constraints, "--ignore-video-encoder-constraints"),
            (self.no_mipmaps, "--no-mipmaps"),
            (self.no_window_aspect_ratio_lock, "--no-window-aspect-ratio-lock"),
            (self.print_fps, "--print-fps"),
            (self.no_cleanup, "--no-cleanup"),
            (self.no_terminal_title, "--no-terminal-title"),
            (self.no_vd_destroy_content, "--no-vd-destroy-content"),
            (self.no_vd_system_decorations, "--no-vd-system-decorations"),
            (self.vd_desktop_mode, "--vd-desktop-mode"),
            (self.flex_display, "--flex-display"),
            (self.select_usb, "--select-usb"),
            (self.select_tcpip, "--select-tcpip"),
            (self.otg, "--otg"),
            (self.force_adb_forward, "--force-adb-forward"),
            (self.kill_adb_on_close, "--kill-adb-on-close"),
            (self.legacy_paste, "--legacy-paste"),
            (self.prefer_text, "--prefer-text"),
            (self.raw_key_events, "--raw-key-events"),
            (self.no_key_repeat, "--no-key-repeat"),
            (self.require_audio, "--require-audio"),
            (self.camera_torch, "--camera-torch"),
            (self.camera_high_speed, "--camera-high-speed"),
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

        fn push_float(parts: &mut Vec<String>, flag: &str, value: &str) {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return;
            }
            if let Ok(num) = trimmed.parse::<f32>() {
                if num.is_finite() {
                    parts.push(format!("{flag}={trimmed}"));
                }
            }
        }

        fn push_value(parts: &mut Vec<String>, flag: &str, value: &str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                parts.push(format!("{flag}={trimmed}"));
            }
        }

        fn push_quoted(parts: &mut Vec<String>, flag: &str, value: &str) {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return;
            }
            let clean = trimmed.trim_matches('"').replace('"', "");
            if clean.chars().any(char::is_whitespace) {
                parts.push(format!("{flag}=\"{clean}\""));
            } else {
                parts.push(format!("{flag}={clean}"));
            }
        }

        // 固定码率 CBR 与编码器扩展参数合并为单个 --video-codec-options（不重复写入 bitrate-mode）
        let mut codec_opts: Vec<String> = self
            .video_codec_options
            .split(',')
            .map(str::trim)
            .filter(|e| !e.is_empty() && !is_bitrate_mode_entry(e))
            .map(str::to_string)
            .collect();
        if self.cbr {
            codec_opts.push("bitrate-mode=2".to_string());
        }
        if !codec_opts.is_empty() {
            parts.push(format!("--video-codec-options={}", codec_opts.join(",")));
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
        push_value(&mut parts, "--video-bit-rate", &self.video_bit_rate);
        push_value(&mut parts, "--render-driver", &self.render_driver);
        push_value(&mut parts, "--video-codec", &self.video_codec);
        push_value(&mut parts, "--audio-source", &self.audio_source);
        push_value(&mut parts, "--display-orientation", &self.orientation);
        push_value(&mut parts, "--keyboard", &self.keyboard_mode);
        push_value(&mut parts, "--mouse", &self.mouse_mode);
        push_value(&mut parts, "--shortcut-mod", &self.shortcut_mod);
        push_value(&mut parts, "--video-encoder", &self.video_encoder);
        push_value(&mut parts, "--hwdec", &self.hwdec);
        push_value(&mut parts, "--render-fit", &self.render_fit);
        push_value(&mut parts, "--video-source", &self.video_source);
        push_number(&mut parts, "--min-size-alignment", &self.min_size_alignment, 1, 2);
        push_number(&mut parts, "--video-buffer", &self.video_buffer, 0, 7);
        push_value(&mut parts, "--crop", &self.crop);
        push_float(&mut parts, "--angle", &self.angle);
        push_value(&mut parts, "--capture-orientation", &self.capture_orientation);
        push_number(&mut parts, "--display-id", &self.display_id, 0, 8);
        push_value(&mut parts, "--display-ime-policy", &self.display_ime_policy);
        push_value(&mut parts, "--background-color", &self.background_color);
        push_number(&mut parts, "--window-width", &self.window_width, 100, 5);
        if self.new_display_enabled {
            let spec = self.new_display_spec.trim();
            if spec.is_empty() {
                parts.push("--new-display".to_string());
            } else {
                parts.push(format!("--new-display={spec}"));
            }
        }
        push_value(&mut parts, "--vd-name", &self.vd_name);
        push_value(&mut parts, "--audio-bit-rate", &self.audio_bit_rate);
        push_value(&mut parts, "--audio-codec", &self.audio_codec);
        push_value(&mut parts, "--audio-encoder", &self.audio_encoder);
        push_value(&mut parts, "--audio-codec-options", &self.audio_codec_options);
        push_number(&mut parts, "--audio-buffer", &self.audio_buffer, 0, 7);
        push_number(&mut parts, "--audio-output-buffer", &self.audio_output_buffer, 0, 7);
        push_value(&mut parts, "--gamepad", &self.gamepad_mode);
        push_value(&mut parts, "--mouse-bind", &self.mouse_bind);
        push_value(&mut parts, "--start-app", &self.start_app);
        push_quoted(&mut parts, "--push-target", &self.push_target);
        push_value(&mut parts, "--port", &self.port);
        push_value(&mut parts, "--tunnel-host", &self.tunnel_host);
        push_number(&mut parts, "--tunnel-port", &self.tunnel_port, 1, 5);
        push_value(&mut parts, "--verbosity", &self.verbosity);
        push_value(&mut parts, "--pause-on-exit", &self.pause_on_exit);
        push_number(&mut parts, "--time-limit", &self.time_limit, 1, 7);
        let tcpip = self.tcpip.trim();
        if !tcpip.is_empty() {
            if tcpip.eq_ignore_ascii_case("auto") || tcpip == "1" {
                parts.push("--tcpip".to_string());
            } else {
                parts.push(format!("--tcpip={tcpip}"));
            }
        }
        push_quoted(&mut parts, "--record", &self.record_path);
        push_value(&mut parts, "--record-format", &self.record_format);
        push_value(&mut parts, "--record-orientation", &self.record_orientation);
        push_value(&mut parts, "--camera-id", &self.camera_id);
        push_value(&mut parts, "--camera-facing", &self.camera_facing);
        push_value(&mut parts, "--camera-size", &self.camera_size);
        push_number(&mut parts, "--camera-fps", &self.camera_fps, 1, 3);
        push_value(&mut parts, "--camera-ar", &self.camera_ar);
        push_float(&mut parts, "--camera-zoom", &self.camera_zoom);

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
    fn fixed_bitrate_cbr_roundtrip_and_merge_codec_options() {
        let raw = "--video-bit-rate=15M --video-codec-options=profile=1,bitrate-mode:int=2,level=5";
        let st = ScrcpyArgsState::parse(raw);
        assert!(st.cbr);
        assert_eq!(st.video_codec_options, "profile=1,level=5");
        let rebuilt = st.to_args();
        assert!(rebuilt.contains("--video-codec-options=profile=1,level=5,bitrate-mode=2"), "{rebuilt}");
        assert_eq!(rebuilt.matches("bitrate-mode").count(), 1);
        let mut off = ScrcpyArgsState::parse(&rebuilt);
        off.cbr = false;
        let rebuilt_off = off.to_args();
        assert!(!rebuilt_off.contains("bitrate-mode"), "{rebuilt_off}");
        assert!(rebuilt_off.contains("--video-codec-options=profile=1,level=5"));
        let cbr_only = ScrcpyArgsState { cbr: true, ..Default::default() }.to_args();
        assert_eq!(cbr_only, "--video-codec-options=bitrate-mode=2");
    }

    #[test]
    fn advanced_options_roundtrip() {
        let raw = "--no-video --no-playback --new-display=1920x1080/420 --vd-name=desk --pause-on-exit=if-error --tcpip=auto --hwdec=d3d11va --render-fit=unscaled --video-source=camera --camera-facing=back --camera-fps=30 --audio-codec=aac --audio-bit-rate=192K --record=\"D:\\cap ture.mp4\" --record-format=mkv --verbosity=debug --crop=1080:1920:0:0 --angle=90.5 --mouse-bind=bhsn:xxxx --force-adb-forward";
        let st = ScrcpyArgsState::parse(raw);
        assert!(st.no_video && st.no_playback && st.force_adb_forward);
        assert!(st.new_display_enabled);
        assert_eq!(st.new_display_spec, "1920x1080/420");
        assert_eq!(st.vd_name, "desk");
        assert_eq!(st.pause_on_exit, "if-error");
        assert_eq!(st.tcpip, "auto");
        assert_eq!(st.hwdec, "d3d11va");
        assert_eq!(st.render_fit, "unscaled");
        assert_eq!(st.video_source, "camera");
        assert_eq!(st.camera_facing, "back");
        assert_eq!(st.audio_codec, "aac");
        assert_eq!(st.audio_bit_rate, "192K");
        assert_eq!(st.record_path, "D:\\cap ture.mp4");
        assert_eq!(st.record_format, "mkv");
        assert_eq!(st.verbosity, "debug");
        assert_eq!(st.crop, "1080:1920:0:0");
        assert_eq!(st.angle, "90.5");
        let rebuilt = st.to_args();
        assert!(rebuilt.contains("--new-display=1920x1080/420"));
        assert!(rebuilt.contains("--pause-on-exit=if-error"));
        assert!(rebuilt.contains("--tcpip"));
        assert!(!rebuilt.contains("--tcpip="));
        assert!(rebuilt.contains("--record=\"D:\\cap ture.mp4\""), "{rebuilt}");
        let re = ScrcpyArgsState::parse(&rebuilt);
        assert!(re.new_display_enabled && re.cbr == false);
        assert_eq!(re.audio_codec, "aac");
        assert_eq!(re.record_format, "mkv");
        assert_eq!(re.extra_args, "");
    }

    #[test]
    fn parse_ctrl_shift_f9() {
        let (mods, vk) = parse_hotkey("Ctrl+Shift+F9").unwrap();
        assert_eq!(mods, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT);
        assert_eq!(vk, 0x78);
    }
}
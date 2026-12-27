//! 定时关机与倒计时悬浮胶囊：
//! - 倒计时完全由本程序管理（到期时以 `CREATE_NO_WINDOW` 调用 `shutdown.exe /s /t 0`），
//!   因此应用退出或重启时只需销毁胶囊并丢弃计时器即可清理干净，不会遗留系统级关机计划；
//! - 悬浮胶囊为按需创建的无边框置顶 Slint 窗口，固定定位在主显示器工作区右下角；
//!   全局鼠标穿透（WS_EX_TRANSPARENT | WS_EX_LAYERED），不拦截任何悬停/点击，取消统一走托盘菜单；
//! - 最后 60 秒只弹一次提醒卡片；托盘菜单文字由主循环同步实时倒计时；
//! - 「立即关机」使用原生确认框，取消或退出时释放胶囊窗口。

use crate::shutdown_pill_ui::ShutdownPillWindow;
use crate::theme;
use crate::toast::ToastManager;
use slint::{ComponentHandle, PhysicalPosition, Timer};
use std::time::{Duration, Instant};

// 与 ui/shutdown_pill.slint 一致：视觉胶囊高 30 + 四周 8px 透明阴影留白 = 46px 窗口；
// 窗口宽随文本自适应（156–172px，视觉胶囊 140–156px）。
const PILL_W_LOGICAL: f32 = 172.0;
const PILL_H_LOGICAL: f32 = 46.0;

struct PillRuntime {
    window: ShutdownPillWindow,
}

#[derive(Default)]
pub struct ShutdownManager {
    deadline: Option<Instant>,
    warned_60s: bool,
    pill: Option<PillRuntime>,
    /// 正在播放关闭动画（180ms）的胶囊，190ms 后隐藏销毁
    closing_pill: Option<(PillRuntime, Instant)>,
    last_pill_text: String,
    last_pill_warning: bool,
}

impl ShutdownManager {
    /// 启动（或替换）定时关机倒计时。
    pub fn start(&mut self, seconds: u64) -> Result<(), String> {
        if seconds == 0 {
            return Err("关机倒计时必须大于0秒".to_string());
        }
        self.cleanup();
        let pill = PillRuntime::new()?;
        let text = countdown_text(seconds);
        pill.window.set_countdown_text(text.as_str().into());
        let initial_warning = pill_warning(seconds);
        pill.window.set_warning(initial_warning);
        self.last_pill_text = text;
        self.last_pill_warning = initial_warning;
        self.deadline = Some(Instant::now() + Duration::from_secs(seconds));
        self.warned_60s = false;
        self.pill = Some(pill);
        Ok(())
    }

    /// 深浅主题 / 系统字体变化时热更新悬浮胶囊
    pub fn apply_theme(&self, snap: &crate::theme::ThemeSnapshot) {
        if let Some(pill) = self.pill.as_ref() {
            theme::apply_to_pill(&pill.window, snap);
        }
    }

    /// 取消倒计时：播放 180ms 关闭动画后销毁胶囊窗口。
    pub fn cancel(&mut self) {
        self.deadline = None;
        self.warned_60s = false;
        self.last_pill_text.clear();
        self.last_pill_warning = false;
        if let Some(pill) = self.pill.take() {
            pill.window.set_closing(true);
            self.closing_pill = Some((pill, Instant::now() + Duration::from_millis(190)));
        }
    }

    /// 取消倒计时、立即销毁悬浮胶囊（应用退出 / 重启 / 替换倒计时清理入口）。
    pub fn cleanup(&mut self) {
        self.deadline = None;
        self.warned_60s = false;
        self.last_pill_text.clear();
        self.last_pill_warning = false;
        if let Some(pill) = self.pill.take() {
            let _ = pill.window.hide();
            drop(pill);
        }
        if let Some((pill, _)) = self.closing_pill.take() {
            let _ = pill.window.hide();
            drop(pill);
        }
    }

    /// 主循环 250ms tick：
    /// - 返回 `Some(remaining_secs)` 表示倒计时仍在进行（用于刷新托盘菜单文字）；
    /// - 返回 `None` 表示已取消 / 结束 / 到期（到期时会在此处触发关机）。
    pub fn tick(&mut self, toasts: &ToastManager, notif_display_ms: u64) -> Option<u64> {
        let now = Instant::now();
        // 回收已播完关闭动画的胶囊窗口
        if let Some((_, due)) = self.closing_pill.as_ref() {
            if now >= *due {
                if let Some((pill, _)) = self.closing_pill.take() {
                    let _ = pill.window.hide();
                    drop(pill);
                }
            }
        }
        let deadline = self.deadline?;
        if now >= deadline {
            self.cleanup();
            execute_shutdown_now();
            return None;
        }
        let remaining = deadline.duration_since(now);
        let secs = ((remaining.as_millis() as u64) + 999) / 1000;
        let secs = secs.max(1);

        let warning = pill_warning(secs);
        if let Some(pill) = self.pill.as_ref() {
            let text = countdown_text(secs);
            if text != self.last_pill_text {
                pill.window.set_countdown_text(text.as_str().into());
                self.last_pill_text = text;
            }
            if warning != self.last_pill_warning {
                pill.window.set_warning(warning);
                self.last_pill_warning = warning;
            }
        }

        // 预警色在剩余不足 5 分钟时切换；最后 60 秒的提醒卡片仍只弹一次
        if secs <= 60 && !self.warned_60s {
            self.warned_60s = true;
            toasts.show_toned(
                "关机倒计时提醒",
                &format!("系统将在{secs}秒后关机，可在托盘菜单「定时关机 → 取消」中中止。"),
                "timer",
                notif_display_ms.max(3000),
                2,
            );
        }

        Some(secs)
    }

    /// 弹出原生确认框；确认后立即关机（替代 `shutdown /s /t 0`）。
    pub fn confirm_and_shutdown_now(&mut self) -> bool {
        if !confirm_immediate_dialog() {
            return false;
        }
        self.cleanup();
        execute_shutdown_now();
        true
    }
}

/// 胶囊预警判据：剩余不足 5 分钟（< 300 秒）时切换为 Theme.error 图标。
fn pill_warning(secs: u64) -> bool {
    secs < 300
}

pub fn countdown_text(secs: u64) -> String {
    format!("{} 后关机", format_clock(secs))
}

pub fn format_clock(secs: u64) -> String {
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

impl PillRuntime {
    fn new() -> Result<Self, String> {
        let window = ShutdownPillWindow::new()
            .map_err(|e| format!("创建倒计时悬浮胶囊失败：{e}"))?;
        theme::apply_to_pill(&window, &theme::snapshot());

        // 先按主显示器工作区右下角摆放并套用穿透/置顶样式，再显示；显示后按真实尺寸/DPI 再校准一次，
        // 避免高 DPI 或 winit 初始化冲掉扩展样式。
        position_pill_bottom_right(&window);
        window
            .show()
            .map_err(|e| format!("显示倒计时悬浮胶囊失败：{e}"))?;
        position_pill_bottom_right(&window);

        // show() 后下一帧触发弹出动画（opacity 0->1 + y +10->0，240ms），并再次校准坐标与扩展样式
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_millis(16), move || {
            if let Some(win) = weak.upgrade() {
                win.set_shown(true);
                position_pill_bottom_right(&win);
            }
        });

        Ok(Self { window })
    }
}

/// 主显示器工作区（SPI_GETWORKAREA，不含任务栏），不跟随鼠标所在显示器。
#[cfg(windows)]
fn primary_work_area() -> (i32, i32, i32, i32) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut rect = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() && rect.right > rect.left && rect.bottom > rect.top {
        (rect.left, rect.top, rect.right, rect.bottom)
    } else {
        (0, 0, 1920, 1040)
    }
}

#[cfg(not(windows))]
fn primary_work_area() -> (i32, i32, i32, i32) {
    (0, 0, 1920, 1040)
}

/// 固定定位到主显示器工作区右下角，视觉胶囊距任务栏上缘和屏幕右缘均为 6dp：
/// 窗口四周各有 8dp 透明阴影留白，因此窗口坐标按「工作区边缘 + 8dp 留白 - 6dp 间距」计算
/// （等效 window_gap = -2dp，即 window_x = right - window_w - gap + margin），
/// 同时重新校准置顶、无任务栏与鼠标穿透样式。
fn position_pill_bottom_right(window: &ShutdownPillWindow) {
    let (work_left, work_top, work_right, work_bottom) = primary_work_area();
    let scale = window.window().scale_factor().max(0.5);
    let size = window.window().size();
    let pill_w = if size.width > 0 {
        size.width as i32
    } else {
        (PILL_W_LOGICAL * scale).round() as i32
    };
    let pill_h = if size.height > 0 {
        size.height as i32
    } else {
        (PILL_H_LOGICAL * scale).round() as i32
    };
    let visible_gap = (6.0 * scale).round() as i32;
    let window_margin = (8.0 * scale).round() as i32;
    let x = (work_right - pill_w - visible_gap + window_margin).max(work_left);
    let y = (work_bottom - pill_h - visible_gap + window_margin).max(work_top);
    window.window().set_position(PhysicalPosition::new(x, y));
    // 位置/尺寸更新后校准置顶、任务栏隐藏与鼠标穿透样式（幂等；未显示时自动跳过）
    theme::apply_click_through_tool_window(window);
}

#[cfg(windows)]
fn confirm_immediate_dialog() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
        MESSAGEBOX_STYLE,
    };
    let text = HSTRING::from("确定要立即关机吗？\n未保存的工作可能丢失。");
    let caption = HSTRING::from("MD3 Notify · 立即关机");
    let style = MESSAGEBOX_STYLE(
        MB_YESNO.0 | MB_ICONWARNING.0 | MB_SETFOREGROUND.0 | MB_TOPMOST.0,
    );
    let result = unsafe { MessageBoxW(None, &text, &caption, style) };
    result == IDYES
}

#[cfg(not(windows))]
fn confirm_immediate_dialog() -> bool {
    false
}

fn execute_shutdown_now() {
    let mut cmd = std::process::Command::new("shutdown.exe");
    cmd.args(["/s", "/t", "0"]);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_warning_threshold_is_under_five_minutes() {
        assert!(!pill_warning(300));
        assert!(pill_warning(299));
        assert!(pill_warning(60));
        assert!(pill_warning(1));
    }

    #[test]
    fn formats_countdown_clock() {
        assert_eq!(format_clock(59), "00:59");
        assert_eq!(format_clock(90), "01:30");
        assert_eq!(format_clock(3661), "01:01:01");
        assert_eq!(countdown_text(300), "05:00 后关机");
        assert_eq!(countdown_text(7198), "01:59:58 后关机");
    }
}

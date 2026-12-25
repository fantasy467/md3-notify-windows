//! 定时关机与倒计时悬浮胶囊：
//! - 倒计时完全由本程序管理（到期时以 `CREATE_NO_WINDOW` 调用 `shutdown.exe /s /t 0`），
//!   因此应用退出或重启时只需销毁胶囊并丢弃计时器即可清理干净，不会遗留系统级关机计划；
//! - 悬浮胶囊为按需创建的无边框置顶 Slint 窗口，可按住胶囊拖动（Rust 端定时读取全局鼠标位置移动窗口），
//!   位置始终钳制在当前显示器工作区内；
//! - 最后 60 秒只弹一次提醒卡片；托盘菜单文字由主循环同步实时倒计时；
//! - 「立即关机」使用原生确认框，取消或退出时释放胶囊窗口与拖动计时器。

use crate::shutdown_pill_ui::ShutdownPillWindow;
use crate::theme;
use crate::toast::{self, ToastManager};
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

// 与 ui/shutdown_pill.slint 一致：260x40 视觉胶囊 + 四周 8px 透明阴影留白 = 276x56 窗口
const PILL_W_LOGICAL: f32 = 276.0;
const PILL_H_LOGICAL: f32 = 56.0;
const DRAG_TICK_MS: u64 = 16;

struct PillDrag {
    _timer: Rc<Timer>,
}

struct PillRuntime {
    window: ShutdownPillWindow,
    cancel_flag: Rc<Cell<bool>>,
    _drag: PillDrag,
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
        pill.window.set_warning(false);
        self.last_pill_text = text;
        self.last_pill_warning = false;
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

    /// 取消倒计时、立即销毁悬浮胶囊与拖动计时器（应用退出 / 重启 / 替换倒计时清理入口）。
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

        let cancelled = self
            .pill
            .as_ref()
            .map(|pill| pill.cancel_flag.replace(false))
            .unwrap_or(false);
        if cancelled {
            self.cancel();
            return None;
        }

        let warning = secs <= 60;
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

        if warning && !self.warned_60s {
            self.warned_60s = true;
            toasts.show_toned(
                "关机倒计时提醒",
                &format!("系统将在{secs}秒后关机，可点击悬浮胶囊的「取消」按钮中止。"),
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

pub fn countdown_text(secs: u64) -> String {
    format!("将在{}后关机", format_clock(secs))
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
        let cancel_flag = Rc::new(Cell::new(false));
        {
            let flag = Rc::clone(&cancel_flag);
            window.on_cancel_clicked(move || flag.set(true));
        }
        let drag = PillDrag::attach(&window);

        // 先按估算位置摆放再显示，显示后按真实窗口尺寸/DPI 再钳制一次，避免高 DPI 下偏出工作区
        position_pill_bottom_center(&window);
        window
            .show()
            .map_err(|e| format!("显示倒计时悬浮胶囊失败：{e}"))?;
        theme::apply_no_activate_tool_window(&window);
        position_pill_bottom_center(&window);
        // 位置/尺寸更新后再执行一次置顶 + 无任务栏图标样式校准（幂等）
        theme::apply_no_activate_tool_window(&window);
        // show() 后下一帧触发弹出动画（opacity 0->1 + y +12->0，260ms）
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_millis(16), move || {
            if let Some(win) = weak.upgrade() {
                win.set_shown(true);
            }
        });

        Ok(Self {
            window,
            cancel_flag,
            _drag: drag,
        })
    }
}

fn position_pill_bottom_center(window: &ShutdownPillWindow) {
    let work = toast::screen_work_area();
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
    let max_x = (work.right - pill_w).max(work.left);
    let max_y = (work.bottom - pill_h).max(work.top);
    let x = (work.left + (work.right - work.left - pill_w) / 2).clamp(work.left, max_x);
    // 窗口底部含 8px 阴影留白，视觉胶囊距工作区底部约 20px
    let bottom_gap = (12.0 * scale).round() as i32;
    let y = (work.bottom - pill_h - bottom_gap).clamp(work.top, max_y);
    window.window().set_position(PhysicalPosition::new(x, y));
    // 位置/尺寸更新后校准置顶与任务栏隐藏样式（未显示时内部自动跳过）
    theme::apply_no_activate_tool_window(window);
}

impl PillDrag {
    fn attach(window: &ShutdownPillWindow) -> Self {
        let state = Rc::new(RefCell::new(DragState {
            active: false,
            start_cursor: (0, 0),
            start_pos: (0, 0),
        }));
        let timer = Rc::new(Timer::default());
        let weak = window.as_weak();
        let state_for_start = Rc::clone(&state);
        let timer_for_start = Rc::clone(&timer);

        window.on_drag_start(move || {
            let Some(win) = weak.upgrade() else {
                return;
            };
            let Some(cursor) = toast::cursor_position() else {
                return;
            };
            let pos = win.window().position();
            {
                let mut st = state_for_start.borrow_mut();
                st.active = true;
                st.start_cursor = cursor;
                st.start_pos = (pos.x, pos.y);
            }

            timer_for_start.stop();
            let weak_tick = weak.clone();
            let state_tick = Rc::clone(&state_for_start);
            let timer_tick = Rc::clone(&timer_for_start);
            timer_for_start.start(
                TimerMode::Repeated,
                Duration::from_millis(DRAG_TICK_MS),
                move || {
                    let Some(win) = weak_tick.upgrade() else {
                        timer_tick.stop();
                        return;
                    };
                    if !left_button_down() {
                        if let Ok(mut st) = state_tick.try_borrow_mut() {
                            st.active = false;
                        }
                        timer_tick.stop();
                        return;
                    }
                    let Some(cursor) = toast::cursor_position() else {
                        return;
                    };
                    let (start_cursor, start_pos) = match state_tick.try_borrow() {
                        Ok(st) if st.active => (st.start_cursor, st.start_pos),
                        _ => return,
                    };
                    let size = win.window().size();
                    let work = toast::screen_work_area();
                    let max_x = (work.right - size.width as i32).max(work.left);
                    let max_y = (work.bottom - size.height as i32).max(work.top);
                    let nx = (start_pos.0 + cursor.0 - start_cursor.0).clamp(work.left, max_x);
                    let ny = (start_pos.1 + cursor.1 - start_cursor.1).clamp(work.top, max_y);
                    win.window().set_position(PhysicalPosition::new(nx, ny));
                    // 拖动位置更新后再次校准置顶与任务栏隐藏样式（幂等）
                    theme::apply_no_activate_tool_window(&win);
                },
            );
        });

        Self { _timer: timer }
    }
}

struct DragState {
    active: bool,
    start_cursor: (i32, i32),
    start_pos: (i32, i32),
}

#[cfg(windows)]
fn left_button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    let state = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) };
    (state as u16 & 0x8000) != 0
}

#[cfg(not(windows))]
fn left_button_down() -> bool {
    false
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
    fn formats_countdown_clock() {
        assert_eq!(format_clock(59), "00:59");
        assert_eq!(format_clock(90), "01:30");
        assert_eq!(format_clock(3661), "01:01:01");
        assert_eq!(countdown_text(300), "将在05:00后关机");
    }
}
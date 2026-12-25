//! MD3 通知卡片栈（参考 sonner 的多卡片堆叠 + floating-ui 的贴边防裁切）。
//!
//! - 多条通知同时存在时：最新卡片在最前，下方（更早的）卡片按深度向上/下缩进并微缩，露出边缘；
//! - 鼠标悬停在任意卡片区域时：整个栈平滑展开成竖向列表，并暂停所有卡片的自动消失计时；
//!   鼠标移开后短暂宽限再收拢，恢复倒计时；
//! - 每次显示卡片前读取当前鼠标所在显示器（退回主屏）的可用工作区（Win32
//!   `MonitorFromPoint` + `GetMonitorInfoW(rcWork)`，失败时退回 `SPI_GETWORKAREA`），
//!   把卡片坐标钳制在工作区内，保证任务栏、多屏、不同 DPI 下都不被裁切。

use crate::theme::{self, ThemeSnapshot};
use crate::toast_ui::ToastWindow;
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// 与 `ui/toast.slint` 中的窗口尺寸保持一致（逻辑像素，含 12px 阴影留白）
const CARD_W_LOGICAL: f32 = 384.0;
const CARD_H_LOGICAL: f32 = 104.0;
/// MD3E 视觉卡尺寸：360 宽、80 高（min-h 64 约束下正好容纳单行标题 + 最多 2 行正文）
const VISUAL_W_LOGICAL: f32 = 360.0;
const VISUAL_H_LOGICAL: f32 = 80.0;
const SHADOW_MARGIN_LOGICAL: f32 = 12.0;
const TICK_MS: u64 = 20;
const COLLAPSE_STEP_LOGICAL: f32 = 12.0;
const COLLAPSE_SCALE_STEP: f32 = 0.06;
const COLLAPSE_SCALE_MIN: f32 = 0.82;
const HOVER_GRACE_TICKS: u8 = 10; // 离开后约 200ms 再收拢，避免展开动画中误收拢

#[derive(Debug, Clone)]
pub struct ToastSettings {
    pub card_position: String,
    pub top_offset_px: i32,
    pub edge_offset_px: i32,
    pub toast_gap_px: i32,
    pub corner_radius: i32,
    pub max_stacked_toasts: usize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WorkArea {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

struct ToastEntry {
    _id: u64,
    win: ToastWindow,
    dismiss_requested: Rc<Cell<bool>>,
    remaining_ms: f64,
    cur_x: f32,
    cur_y: f32,
    target_x: f32,
    target_y: f32,
    applied_scale: f32,
    applied_hovered: bool,
    applied_anchor_bottom: bool,
    applied_pos: Option<(i32, i32)>,
    shown: bool,
}

struct StackState {
    /// index 0 = 最新（最前面的）卡片
    entries: Vec<ToastEntry>,
    expanded: bool,
    hover_grace_ticks: u8,
    work_area: Option<WorkArea>,
    refresh_ticks: u32,
    next_id: u64,
    cursor: Option<(i32, i32)>,
}

pub struct ToastManager {
    state: Rc<RefCell<StackState>>,
    timer: Rc<Timer>,
    settings: Rc<RefCell<ToastSettings>>,
    timer_running: Rc<Cell<bool>>,
    theme: Rc<RefCell<ThemeSnapshot>>,
}

impl ToastManager {
    pub fn new(settings: ToastSettings) -> Self {
        let state = Rc::new(RefCell::new(StackState {
            entries: Vec::new(),
            expanded: false,
            hover_grace_ticks: 0,
            work_area: None,
            refresh_ticks: 0,
            next_id: 0,
            cursor: None,
        }));
        let timer = Rc::new(Timer::default());
        let timer_running = Rc::new(Cell::new(false));

        Self {
            state,
            timer,
            settings: Rc::new(RefCell::new(settings)),
            timer_running,
            theme: Rc::new(RefCell::new(theme::snapshot())),
        }
    }

    /// 深浅主题 / 系统字体 / 阴影开关变化时，热更新所有在屏卡片
    pub fn apply_theme(&self, snap: &ThemeSnapshot) {
        *self.theme.borrow_mut() = snap.clone();
        for entry in &self.state.borrow().entries {
            theme::apply_to_toast(&entry.win, snap);
        }
    }

    /// 设置窗口点击「应用」后热更新卡片栈布局与上限
    pub fn update_settings(&self, new_settings: ToastSettings) {
        let radius = new_settings.corner_radius as f32;
        let max_cards = new_settings.max_stacked_toasts.max(1);
        {
            let mut st = self.state.borrow_mut();
            while st.entries.len() > max_cards {
                if let Some(old) = st.entries.pop() {
                    let _ = old.win.hide();
                }
            }
            let anchor_bottom = !anchor_is_top(&new_settings.card_position);
            for entry in &mut st.entries {
                entry.win.set_card_radius(radius);
                if entry.applied_anchor_bottom != anchor_bottom {
                    entry.win.set_anchor_bottom(anchor_bottom);
                    entry.applied_anchor_bottom = anchor_bottom;
                }
            }
        }
        *self.settings.borrow_mut() = new_settings;
    }

    /// 当前是否有卡片正在显示（调试 / 退出清理用）
    #[allow(dead_code)]
    pub fn active_count(&self) -> usize {
        self.state.borrow().entries.len()
    }

    /// 弹出一张 MD3 卡片；`badge` 仅用于映射左侧图标（不再渲染文字角标）。
    pub fn show(&self, title: &str, body: &str, badge: &str, duration_ms: u64) {
        self.show_toned(title, body, icon_for_badge(badge), duration_ms, 0);
    }

    /// 按 MD3E tone 弹卡：0=默认信息，1=成功（绿色卡），2=错误（红色卡）。
    pub fn show_toned(
        &self,
        title: &str,
        body: &str,
        icon: &str,
        duration_ms: u64,
        tone: i32,
    ) {
        let settings = self.settings.borrow().clone();
        let theme_snap = self.theme.borrow().clone();
        let win = match ToastWindow::new() {
            Ok(win) => win,
            Err(_) => return,
        };
        win.set_toast_title(title.into());
        win.set_toast_body(body.into());
        win.set_toast_icon(icon.into());
        win.set_tone(tone);
        win.set_card_radius(settings.corner_radius as f32);
        win.set_stack_scale(1.0);
        win.set_hovered(false);
        let anchor_bottom = !anchor_is_top(&settings.card_position);
        win.set_anchor_bottom(anchor_bottom);
        theme::apply_to_toast(&win, &theme_snap);

        let dismiss_requested = Rc::new(Cell::new(false));
        {
            let flag = Rc::clone(&dismiss_requested);
            win.on_dismissed(move || flag.set(true));
        }
        {
            let flag = Rc::clone(&dismiss_requested);
            win.on_clicked(move || flag.set(true));
        }

        {
            let mut st = self.state.borrow_mut();
            // 每次显示新卡片前重新读取可用工作区（贴边钳制 / 多屏切换）
            st.work_area = Some(screen_work_area());
            st.next_id += 1;
            let id = st.next_id;
            let duration = duration_ms.max(600) as f64;
            st.entries.insert(
                0,
                ToastEntry {
                    _id: id,
                    win,
                    dismiss_requested,
                    remaining_ms: duration,
                    cur_x: 0.0,
                    cur_y: 0.0,
                    target_x: 0.0,
                    target_y: 0.0,
                    applied_scale: 1.0,
                    applied_hovered: false,
                    applied_anchor_bottom: anchor_bottom,
                    applied_pos: None,
                    shown: false,
                },
            );

            // 超出上限时移除最早的卡片
            let max_cards = settings.max_stacked_toasts.max(1);
            while st.entries.len() > max_cards {
                if let Some(old) = st.entries.pop() {
                    let _ = old.win.hide();
                }
            }

            // 新卡片先摆到目标位置再 show，避免先在默认位置闪一下；
            // 已有卡片的 cur 位置保持不变，由后续 tick 平滑过渡到新目标
            apply_layout(&mut st, &settings, true);
            if let Some(entry) = st.entries.first_mut() {
                let _ = entry.win.show();
                theme::apply_no_activate_tool_window(&entry.win);
                entry.shown = true;
            }
        }

        if !self.timer_running.replace(true) {
            // Timer 已在 new() 中启动；这里只在回调因空栈停止后重新启动
            self.timer.stop();
            self.timer.start(
                TimerMode::Repeated,
                Duration::from_millis(TICK_MS),
                {
                    let state = Rc::clone(&self.state);
                    let settings = Rc::clone(&self.settings);
                    let timer = Rc::clone(&self.timer);
                    let running = Rc::clone(&self.timer_running);
                    move || tick(&state, &settings, &timer, &running)
                },
            );
        }
    }
}

fn anchor_is_top(card_position: &str) -> bool {
    card_position.to_ascii_lowercase().contains("top")
}

fn icon_for_badge(badge: &str) -> &'static str {
    match badge {
        "剪贴板" => "clipboard",
        "通知" => "bell",
        "文件" => "folder",
        "关机" | "定时关机" => "timer",
        "成功" | "已发送" | "已复制" => "check",
        "失败" | "错误" => "error",
        "投屏" | "热键" | "设置" | "历史" | "Syncthing" | "系统" => "app",
        _ => "bell",
    }
}

fn tick(
    state: &Rc<RefCell<StackState>>,
    settings: &Rc<RefCell<ToastSettings>>,
    timer: &Rc<Timer>,
    timer_running: &Rc<Cell<bool>>,
) {
    let settings = settings.borrow();
    let mut st = state.borrow_mut();

    // 1. 移除已点击关闭 / 倒计时结束的卡片
    let mut removed: Vec<ToastEntry> = Vec::new();
    let mut idx = 0usize;
    while idx < st.entries.len() {
        if st.entries[idx].dismiss_requested.get() {
            removed.push(st.entries.remove(idx));
        } else {
            idx += 1;
        }
    }

    if st.entries.is_empty() {
        st.expanded = false;
        st.hover_grace_ticks = 0;
        st.work_area = None;
        drop(st);
        for entry in removed {
            let _ = entry.win.hide();
        }
        timer.stop();
        timer_running.set(false);
        // 所有通知卡片收空后回收冷工作集（配合按需窗口销毁保持低常驻内存）
        theme::trim_working_set();
        return;
    }

    // 2. 悬停检测：鼠标位于任意卡片区域 → 展开并暂停计时；移开 → 宽限后收拢恢复计时
    st.cursor = cursor_position();
    st.refresh_ticks = st.refresh_ticks.wrapping_add(1);
    if st.refresh_ticks % 50 == 0 {
        st.work_area = Some(screen_work_area());
    }
    let hovered = match (st.cursor, st.work_area) {
        (Some((cx, cy)), _) => pointer_over_stack(&st, cx, cy),
        _ => false,
    };
    if hovered {
        st.expanded = true;
        st.hover_grace_ticks = HOVER_GRACE_TICKS;
    } else if st.hover_grace_ticks > 0 {
        st.hover_grace_ticks -= 1;
    } else {
        st.expanded = false;
    }
    let paused = st.expanded || st.hover_grace_ticks > 0;

    // 3. 计算目标布局并平滑移动窗口
    apply_layout(&mut st, &settings, true);

    // 4. 未暂停时推进倒计时
    if !paused {
        let dt = TICK_MS as f64;
        let mut expired: Vec<ToastEntry> = Vec::new();
        let mut i = 0usize;
        while i < st.entries.len() {
            st.entries[i].remaining_ms -= dt;
            if st.entries[i].remaining_ms <= 0.0 && !st.entries[i].dismiss_requested.get() {
                expired.push(st.entries.remove(i));
            } else {
                i += 1;
            }
        }
        removed.extend(expired);
    }

    drop(st);
    for entry in removed {
        let _ = entry.win.hide();
    }
}

fn apply_layout(st: &mut StackState, settings: &ToastSettings, animate: bool) {
    let Some(work) = st.work_area else {
        return;
    };
    let count = st.entries.len();
    if count == 0 {
        return;
    }
    // 多窗口共用同一显示器 DPI：取所有卡片窗口中的最大缩放因子（隐藏窗口刚创建时可能是 1.0）
    let scale = st
        .entries
        .iter()
        .map(|e| e.win.window().scale_factor())
        .fold(0.0f32, f32::max)
        .max(0.5);

    let window_w = CARD_W_LOGICAL * scale;
    let window_h = CARD_H_LOGICAL * scale;
    let visual_w = VISUAL_W_LOGICAL * scale;
    let visual_h = VISUAL_H_LOGICAL * scale;
    let margin = SHADOW_MARGIN_LOGICAL * scale;
    let edge = (settings.edge_offset_px.max(0) as f32) * scale;
    let top_offset = (settings.top_offset_px.max(0) as f32) * scale;
    let gap = (settings.toast_gap_px.max(0) as f32) * scale;
    let collapse_step = COLLAPSE_STEP_LOGICAL * scale;

    let pos = settings.card_position.to_ascii_lowercase();
    let anchor_top = pos.contains("top");
    let anchor_left = pos.contains("left");
    let anchor_bottom = !anchor_top;

    let work_left = work.left as f32;
    let work_top = work.top as f32;
    let work_right = work.right as f32;
    let work_bottom = work.bottom as f32;

    // 视觉卡片距工作区边缘 = edge（默认 16px），窗口四周有 12px 透明阴影留白需补偿
    let base_x = if anchor_left {
        work_left + edge - margin
    } else {
        work_right - edge - visual_w - margin
    };
    let max_x = (work_right - window_w).max(work_left);
    let max_y = (work_bottom - window_h).max(work_top);
    let hover_expand = st.expanded;

    for (depth, entry) in st.entries.iter_mut().enumerate() {
        let d = depth as f32;
        let target_x = base_x.clamp(work_left, max_x);
        let target_y_raw = if hover_expand {
            if anchor_top {
                work_top + top_offset - margin + d * (visual_h + gap)
            } else {
                work_bottom - edge - visual_h - margin - d * (visual_h + gap)
            }
        } else if anchor_top {
            work_top + top_offset - margin + d * collapse_step
        } else {
            work_bottom - edge - visual_h - margin - d * collapse_step
        };
        let target_y = target_y_raw.clamp(work_top, max_y);

        let visual_scale = if hover_expand {
            1.0
        } else {
            (1.0 - COLLAPSE_SCALE_STEP * d).max(COLLAPSE_SCALE_MIN)
        };
        if (entry.applied_scale - visual_scale).abs() > 0.001 {
            entry.win.set_stack_scale(visual_scale);
            entry.applied_scale = visual_scale;
        }
        if entry.applied_hovered != hover_expand {
            entry.win.set_hovered(hover_expand);
            entry.applied_hovered = hover_expand;
        }
        if entry.applied_anchor_bottom != anchor_bottom {
            entry.win.set_anchor_bottom(anchor_bottom);
            entry.applied_anchor_bottom = anchor_bottom;
        }

        entry.target_x = target_x;
        entry.target_y = target_y;

        if !entry.shown || !animate {
            entry.cur_x = target_x;
            entry.cur_y = target_y;
        } else {
            // 指数平滑，约 50ms 时间常数，20ms 一帧 ≈ 180ms 内到位
            let alpha = 1.0 - (-(TICK_MS as f32) / 55.0).exp();
            let dx = target_x - entry.cur_x;
            let dy = target_y - entry.cur_y;
            if dx.abs() < 0.4 && dy.abs() < 0.4 {
                entry.cur_x = target_x;
                entry.cur_y = target_y;
            } else {
                entry.cur_x += dx * alpha;
                entry.cur_y += dy * alpha;
            }
        }

        let px = entry.cur_x.round() as i32;
        let py = entry.cur_y.round() as i32;
        if entry.applied_pos != Some((px, py)) {
            entry
                .win
                .window()
                .set_position(PhysicalPosition::new(px, py));
            entry.applied_pos = Some((px, py));
        }
    }
}

fn pointer_over_stack(st: &StackState, cx: i32, cy: i32) -> bool {
    let pad = 2i32;
    for entry in &st.entries {
        let scale = entry.win.window().scale_factor().max(0.5);
        let w = (CARD_W_LOGICAL * scale).round() as i32;
        let h = (CARD_H_LOGICAL * scale).round() as i32;
        // 同时检查当前位置和目标位置，避免展开/收拢动画中鼠标落空导致抖动
        for (px, py) in [
            (entry.cur_x.round() as i32, entry.cur_y.round() as i32),
            (entry.target_x.round() as i32, entry.target_y.round() as i32),
        ] {
            if cx >= px - pad && cx < px + w + pad && cy >= py - pad && cy < py + h + pad {
                return true;
            }
        }
    }
    false
}

#[cfg(windows)]
pub(crate) fn cursor_position() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok()?;
    Some((pt.x, pt.y))
}

#[cfg(not(windows))]
pub(crate) fn cursor_position() -> Option<(i32, i32)> {
    None
}

/// 当前鼠标所在显示器（MONITOR_DEFAULTTONEAREST，退回主屏）的可用工作区 `rcWork`，
/// 避开任务栏与停靠的 AppBar；失败时退回 `SPI_GETWORKAREA`。
#[cfg(windows)]
pub(crate) fn screen_work_area() -> WorkArea {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            pt = POINT { x: 0, y: 0 };
        }
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let r = info.rcWork;
            if r.right > r.left && r.bottom > r.top {
                return WorkArea {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                };
            }
        }
        let mut rect = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && rect.right > rect.left
            && rect.bottom > rect.top
        {
            return WorkArea {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            };
        }
    }
    WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    }
}

#[cfg(not(windows))]
pub(crate) fn screen_work_area() -> WorkArea {
    WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_debuggable() {
        let s = ToastSettings {
            card_position: "BottomRight".into(),
            top_offset_px: 16,
            edge_offset_px: 16,
            toast_gap_px: 8,
            corner_radius: 12,
            max_stacked_toasts: 5,
        };
        assert!(format!("{s:?}").contains("BottomRight"));
    }
}
//! MD3 通知卡片栈（竖向等距排列 + floating-ui 贴边防裁切）。
//!
//! - 多张卡片同时存在时固定基准宽360px、按竖向等距排列（间距使用 `ToastGapPx`，默认8px），
//!   不再使用易错位的缩放重叠；最新卡片按卡片位置停靠在栈的顶部或底部；
//! - 鼠标悬停在任意卡片区域时暂停所有卡片的自动消失计时，移开后恢复；
//! - 每张卡片窗口高度严格等于「卡片 preferred-height + 上下各16px安全边距」；
//! - 每次显示卡片前读取当前鼠标所在显示器（退回主屏）的可用工作区（Win32
//!   `MonitorFromPoint` + `GetMonitorInfoW(rcWork)`，失败时退回 `SPI_GETWORKAREA`），
//!   把卡片坐标钳制在工作区内，保证任务栏、多屏、不同 DPI 下都不被裁切。

use crate::theme::{self, ThemeSnapshot};
use crate::toast_ui::ToastWindow;
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// 外层窗口宽（逻辑像素）：360px 视觉卡 + 左右各16px安全边距
/// ToastWindow 安全边距16px，覆盖 hover 阴影 offset_y 4 + blur 12 外扩
const WINDOW_W_LOGICAL: f32 = 392.0;
const VISUAL_W_LOGICAL: f32 = 360.0;
const SHADOW_MARGIN_LOGICAL: f32 = 16.0;
const TICK_MS: u64 = 16;

/// 卡片点击动作载荷：保留类型 / 路径 / 完整正文 / 来源应用
#[derive(Debug, Clone, Default)]
pub struct ToastPayload {
    pub kind: String,
    pub target_path: Option<String>,
    pub full_text: Option<String>,
    pub source: String,
}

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
    action_requested: Rc<Cell<bool>>,
    payload: ToastPayload,
    remaining_ms: f64,
    cur_x: f32,
    cur_y: f32,
    target_x: f32,
    target_y: f32,
    /// 当前外层窗口高度（逻辑像素，含上下各16px安全边距）；显示后从原生窗口尺寸实时校准
    height_logical: f32,
    applied_hovered: bool,
    applied_pos: Option<(i32, i32)>,
    shown: bool,
}

struct ExitingToast {
    win: ToastWindow,
    /// 190ms 退出动画结束后销毁隐藏
    due: Instant,
}

struct StackState {
    /// index 0 = 最新卡片
    entries: Vec<ToastEntry>,
    /// 正在播放退出动画（opacity + x +36px，180ms）的卡片，190ms 后再隐藏销毁
    exiting: Vec<ExitingToast>,
    work_area: Option<WorkArea>,
    refresh_ticks: u32,
    next_id: u64,
    cursor: Option<(i32, i32)>,
    actions: Vec<ToastPayload>,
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
            exiting: Vec::new(),
            work_area: None,
            refresh_ticks: 0,
            next_id: 0,
            cursor: None,
            actions: Vec::new(),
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

    /// 设置窗口点击「应用」后热更新卡片栈圆角与上限
    pub fn update_settings(&self, new_settings: ToastSettings) {
        let radius = new_settings.corner_radius as f32;
        let max_cards = new_settings.max_stacked_toasts.max(1);
        {
            let mut st = self.state.borrow_mut();
            let now = Instant::now();
            while st.entries.len() > max_cards {
                if let Some(old) = st.entries.pop() {
                    begin_exit(old, &mut st.exiting, now);
                }
            }
            for entry in &mut st.entries {
                entry.win.set_card_radius(radius);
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

    /// 弹出一张带点击动作载荷的通知卡片（folder / clip / notif）
    pub fn show_actionable(
        &self,
        title: &str,
        body: &str,
        badge: &str,
        duration_ms: u64,
        payload: ToastPayload,
    ) {
        self.show_internal(
            title,
            body,
            icon_for_badge(badge),
            duration_ms,
            0,
            payload,
        );
    }

    /// 取出主线程待执行的通知卡片点击动作
    pub fn drain_actions(&self) -> Vec<ToastPayload> {
        std::mem::take(&mut self.state.borrow_mut().actions)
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
        self.show_internal(
            title,
            body,
            icon,
            duration_ms,
            tone,
            ToastPayload::default(),
        );
    }

    fn show_internal(
        &self,
        title: &str,
        body: &str,
        icon: &str,
        duration_ms: u64,
        tone: i32,
        payload: ToastPayload,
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
        win.set_hovered(false);
        theme::apply_to_toast(&win, &theme_snap);

        let dismiss_requested = Rc::new(Cell::new(false));
        let action_requested = Rc::new(Cell::new(false));
        {
            let flag = Rc::clone(&dismiss_requested);
            win.on_dismissed(move || flag.set(true));
        }
        {
            let dismiss_flag = Rc::clone(&dismiss_requested);
            let action_flag = Rc::clone(&action_requested);
            win.on_clicked(move || {
                action_flag.set(true);
                dismiss_flag.set(true);
            });
        }

        let estimated_height = estimate_toast_window_height(body);
        {
            let mut st = self.state.borrow_mut();
            let now = Instant::now();
            // 初始态必须在 show() 前置好：entered=false 表示 opacity0 + y+20px 起点
            win.set_entered(false);
            win.set_closing(false);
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
                    action_requested,
                    payload,
                    remaining_ms: duration,
                    cur_x: 0.0,
                    cur_y: 0.0,
                    target_x: 0.0,
                    target_y: 0.0,
                    height_logical: estimated_height,
                    applied_hovered: false,
                    applied_pos: None,
                    shown: false,
                },
            );

            // 超出上限时按退出动画移除最早的卡片（不闪灭）
            let max_cards = settings.max_stacked_toasts.max(1);
            while st.entries.len() > max_cards {
                if let Some(old) = st.entries.pop() {
                    begin_exit(old, &mut st.exiting, now);
                }
            }

            // 新卡片先摆到目标位置再 show，避免先在默认位置闪一下；
            // 已有卡片的 cur 位置保持不变，仅走一个阻尼步进，由后续 16ms tick 继续平滑滑行
            apply_layout(&mut st, &settings, true);
            let mut need_relayout = false;
            if let Some(entry) = st.entries.first_mut() {
                let _ = entry.win.show();
                theme::apply_no_activate_tool_window(&entry.win);
                entry.shown = true;
                // show() 后下一帧（16ms）触发到终态：opacity 0->1 140ms + y +20->0 320ms
                let weak = entry.win.as_weak();
                Timer::single_shot(Duration::from_millis(16), move || {
                    if let Some(win) = weak.upgrade() {
                        win.set_entered(true);
                    }
                });
                // 窗口高度由 Slint 严格按 card.preferred-height + 32px（上下各16px）计算，显示后读回真实高度校准
                let sf = entry.win.window().scale_factor().max(0.5);
                let ph = entry.win.window().size().height;
                if ph >= 60 {
                    let actual_h = ph as f32 / sf;
                    if (actual_h - entry.height_logical).abs() > 0.5 {
                        entry.height_logical = actual_h;
                        need_relayout = true;
                    }
                }
            }
            // 仅当实际高度与估算不一致时才重排，避免同一帧对已有卡片连续两次阻尼步进
            if need_relayout {
                apply_layout(&mut st, &settings, true);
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

/// 首次显示前估算外层窗口高度（逻辑像素），显示后以 Slint 实际布局高度为准
fn estimate_toast_window_height(body: &str) -> f32 {
    if body.trim().is_empty() {
        return 68.0 + SHADOW_MARGIN_LOGICAL * 2.0; // card min-height 68 + 上下阴影
    }
    let mut lines = 1usize;
    let mut width = 0.0f32;
    const TEXT_WIDTH: f32 = 256.0;
    for ch in body.chars() {
        if ch == '\n' {
            if lines < 2 {
                lines += 1;
                width = 0.0;
            }
            continue;
        }
        let char_w = if ch.is_ascii() { 6.5 } else { 12.0 };
        if width + char_w > TEXT_WIDTH && lines < 2 {
            lines += 1;
            width = char_w;
        } else {
            width += char_w;
        }
    }
    let text_h = 20.0 + 4.0 + lines as f32 * 16.0;
    let content_h = text_h.max(36.0);
    let card_h = (content_h + 24.0).max(68.0);
    card_h + SHADOW_MARGIN_LOGICAL * 2.0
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

fn begin_exit(entry: ToastEntry, exiting: &mut Vec<ExitingToast>, now: Instant) {
    // 先让 Slint 播放退出动画（opacity 1->0 + x 0->+36px，180ms），190ms 后再隐藏销毁
    entry.win.set_closing(true);
    exiting.push(ExitingToast {
        win: entry.win,
        due: now + Duration::from_millis(190),
    });
}

fn tick(
    state: &Rc<RefCell<StackState>>,
    settings: &Rc<RefCell<ToastSettings>>,
    timer: &Rc<Timer>,
    timer_running: &Rc<Cell<bool>>,
) {
    let settings = settings.borrow();
    let mut st = state.borrow_mut();
    let now = Instant::now();

    // 0. 回收退出动画已满 190ms 的卡片窗口
    let mut due_exits: Vec<ExitingToast> = Vec::new();
    let mut exit_idx = 0usize;
    while exit_idx < st.exiting.len() {
        if st.exiting[exit_idx].due <= now {
            due_exits.push(st.exiting.remove(exit_idx));
        } else {
            exit_idx += 1;
        }
    }

    // 1. 已点击关闭 / 执行动作的卡片：立即移出布局并启动退出动画（不闪灭）
    let mut idx = 0usize;
    while idx < st.entries.len() {
        if st.entries[idx].action_requested.get() {
            let entry = st.entries.remove(idx);
            st.actions.push(entry.payload.clone());
            begin_exit(entry, &mut st.exiting, now);
        } else if st.entries[idx].dismiss_requested.get() {
            let entry = st.entries.remove(idx);
            begin_exit(entry, &mut st.exiting, now);
        } else {
            idx += 1;
        }
    }

    if st.entries.is_empty() {
        st.work_area = None;
        let no_exiting = st.exiting.is_empty();
        drop(st);
        for exit in due_exits {
            let _ = exit.win.hide();
        }
        if no_exiting {
            timer.stop();
            timer_running.set(false);
            // 所有通知卡片收空后回收冷工作集（配合按需窗口销毁保持低常驻内存）
            theme::trim_working_set();
        }
        return;
    }

    // 2. 悬停检测：鼠标位于任意卡片区域 → 暂停计时并抬升 hover 阴影档；移开恢复
    st.cursor = cursor_position();
    st.refresh_ticks = st.refresh_ticks.wrapping_add(1);
    if st.refresh_ticks % 50 == 0 {
        st.work_area = Some(screen_work_area());
    }
    let hovered = match (st.cursor, st.work_area) {
        (Some((cx, cy)), _) => pointer_over_stack(&st, cx, cy),
        _ => false,
    };
    for entry in &mut st.entries {
        if entry.applied_hovered != hovered {
            entry.win.set_hovered(hovered);
            entry.applied_hovered = hovered;
        }
    }

    // 3. 竖向等距排列并平滑移动窗口（16ms tick 阻尼插值 current_y -> target_y，不瞬移）
    apply_layout(&mut st, &settings, true);

    // 4. 悬停时暂停倒计时；未悬停时推进倒计时；到期同样先播放退出动画
    if !hovered {
        let dt = TICK_MS as f64;
        let mut i = 0usize;
        while i < st.entries.len() {
            st.entries[i].remaining_ms -= dt;
            if st.entries[i].remaining_ms <= 0.0 && !st.entries[i].dismiss_requested.get() {
                let entry = st.entries.remove(i);
                begin_exit(entry, &mut st.exiting, now);
            } else {
                i += 1;
            }
        }
    }

    drop(st);
    for exit in due_exits {
        let _ = exit.win.hide();
    }
}

fn apply_layout(st: &mut StackState, settings: &ToastSettings, animate: bool) {
    let Some(work) = st.work_area else {
        return;
    };
    if st.entries.is_empty() {
        return;
    }
    // 多窗口共用同一显示器 DPI：取所有卡片窗口中的最大缩放因子（隐藏窗口刚创建时可能是 1.0）
    let scale = st
        .entries
        .iter()
        .map(|e| e.win.window().scale_factor())
        .fold(0.0f32, f32::max)
        .max(0.5);

    // 显示后从原生窗口读回真实高度（严格等于卡片 preferred-height + 上下16px）
    for entry in st.entries.iter_mut() {
        if entry.shown {
            let sf = entry.win.window().scale_factor().max(0.5);
            let ph = entry.win.window().size().height;
            if ph >= 60 {
                entry.height_logical = ph as f32 / sf;
            }
        }
    }

    let window_w = WINDOW_W_LOGICAL * scale;
    let visual_w = VISUAL_W_LOGICAL * scale;
    let margin = SHADOW_MARGIN_LOGICAL * scale;
    let edge = (settings.edge_offset_px.max(0) as f32) * scale;
    let top_offset = (settings.top_offset_px.max(0) as f32) * scale;
    let gap = (settings.toast_gap_px.max(0) as f32) * scale;

    let pos = settings.card_position.to_ascii_lowercase();
    let anchor_top = pos.contains("top");
    let anchor_left = pos.contains("left");

    let work_left = work.left as f32;
    let work_top = work.top as f32;
    let work_right = work.right as f32;
    let work_bottom = work.bottom as f32;

    // 视觉卡片距工作区边缘 = edge（默认16px），窗口四周有16px透明安全边距需补偿
    let base_x = if anchor_left {
        work_left + edge - margin
    } else {
        work_right - edge - visual_w - margin
    };
    let max_x = (work_right - window_w).max(work_left);
    let target_x = base_x.clamp(work_left, max_x);

    // 竖向等距排列：index 0 最新卡片紧贴边缘，更早的卡片依次向内侧排列，卡片间距 = gap，绝不重叠
    let mut cursor = if anchor_top {
        work_top + top_offset
    } else {
        work_bottom - edge
    };

    for entry in st.entries.iter_mut() {
        let window_h = entry.height_logical * scale;
        let max_y = (work_bottom - window_h).max(work_top);
        let target_y_raw = if anchor_top {
            cursor - margin
        } else {
            cursor + margin - window_h
        };
        let target_y = target_y_raw.clamp(work_top, max_y);

        if anchor_top {
            let card_bottom = target_y + window_h - margin;
            cursor = card_bottom + gap;
        } else {
            let card_top = target_y + margin;
            cursor = card_top - gap;
        }

        entry.target_x = target_x;
        entry.target_y = target_y;

        if !entry.shown || !animate {
            entry.cur_x = target_x;
            entry.cur_y = target_y;
        } else {
            // 指数平滑，约50ms时间常数，20ms一帧约180ms内到位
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
            // 位置更新后再次校准置顶与任务栏隐藏样式（幂等快速路径），防止 winit 在窗口移动后冲掉风格
            if entry.shown {
                theme::apply_no_activate_tool_window(&entry.win);
            }
        }
    }
}

fn pointer_over_stack(st: &StackState, cx: i32, cy: i32) -> bool {
    let pad = 2i32;
    for entry in &st.entries {
        let scale = entry.win.window().scale_factor().max(0.5);
        let w = (WINDOW_W_LOGICAL * scale).round() as i32;
        let h = (entry.height_logical * scale).round() as i32;
        // 同时检查当前位置和目标位置，避免布局动画中鼠标落空导致抖动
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
//! MD3 单窗口通知卡片栈（ToastStackWindow）：
//! - 全部活动卡片由同一个透明无框顶层窗口承载；窗口仅在增删卡片/高度变化时调整一次几何，
//!   动画期间严禁逐帧 SetWindowPos；所有卡片的 y 让位、弹出（opacity+y+24→0）、
//!   退出（opacity+x+36）都由 Slint 原生 animate 在同一渲染帧合成；
//! - 常驻卡片（sticky=true，如发送中进度卡）固定在最底部常驻区，不会被普通通知顶走；
//! - replace_key：同类状态卡片原地更新标题/正文并重置倒计时；发送完成时原地变形为成功/失败；
//! - 指针悬停任意卡片区域暂停倒计时并抬升 hover 阴影；所有卡片收空后销毁窗口并回收工作集。

use crate::theme::{self, ThemeSnapshot};
use crate::toast_ui::{ToastCard, ToastStackWindow};
use slint::{ComponentHandle, LogicalSize, Model, ModelRc, PhysicalPosition, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const MARGIN: f32 = 16.0;
const TICK_MS: u64 = 16;
const EXIT_MS: u64 = 190;
const SLOT_COUNT: usize = 10;
const SHRINK_SETTLE_MS: u64 = 340;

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
    pub visual_width_px: f32,
    pub replace_same_key_toast: bool,
    pub pin_sticky_toast_bottom: bool,
    pub disable_animations: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WorkArea {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

/// 弹出卡片时的可选行为（不破坏旧 show/show_toned/show_actionable 调用）
#[derive(Debug, Clone, Default)]
pub struct ToastOptions {
    pub replace_key: Option<String>,
    pub sticky: bool,
    pub loading: bool,
    pub show_progress: bool,
    pub payload: ToastPayload,
}

struct ToastItem {
    id: u64,
    slot: usize,
    seq: u64,
    title: String,
    body: String,
    icon: String,
    tone: i32,
    sticky: bool,
    loading: bool,
    show_progress: bool,
    replace_key: Option<String>,
    payload: ToastPayload,
    remaining_ms: f64,
    exiting: bool,
    exit_due: Option<Instant>,
    entered: bool,
    hovered: bool,
    height_log: f32,
    model_y: f32,
    target_y: f32,
    animate_y: bool,
    action_requested: bool,
    dismiss_requested: bool,
}

struct ToastRuntime {
    win: ToastStackWindow,
    model: Rc<VecModel<ToastCard>>,
}

struct StackState {
    items: Vec<ToastItem>,
    runtime: Option<ToastRuntime>,
    work_area: Option<WorkArea>,
    refresh_ticks: u32,
    next_id: u64,
    next_seq: u64,
    actions: Vec<ToastPayload>,
    cursor: Option<(i32, i32)>,
    hovered: bool,
    win_shown: bool,
    win_x: f32,
    win_y: f32,
    win_w: f32,
    win_h: f32,
    win_scale: f32,
    pending_targets: bool,
    pending_enter: Vec<u64>,
    pending_shrink_due: Option<Instant>,
    last_tick: Option<Instant>,
}

pub struct ToastManager {
    state: Rc<RefCell<StackState>>,
    timer: Rc<Timer>,
    settings: Rc<RefCell<ToastSettings>>,
    timer_running: Rc<Cell<bool>>,
    theme: Rc<RefCell<ThemeSnapshot>>,
    heights: Rc<RefCell<Vec<(i32, f32)>>>,
}

impl ToastManager {
    pub fn new(settings: ToastSettings) -> Self {
        let state = Rc::new(RefCell::new(StackState {
            items: Vec::new(),
            runtime: None,
            work_area: None,
            refresh_ticks: 0,
            next_id: 0,
            next_seq: 0,
            actions: Vec::new(),
            cursor: None,
            hovered: false,
            win_shown: false,
            win_x: 0.0,
            win_y: 0.0,
            win_w: 0.0,
            win_h: 0.0,
            win_scale: 1.0,
            pending_targets: false,
            pending_enter: Vec::new(),
            pending_shrink_due: None,
            last_tick: None,
        }));
        Self {
            state,
            timer: Rc::new(Timer::default()),
            settings: Rc::new(RefCell::new(settings)),
            timer_running: Rc::new(Cell::new(false)),
            theme: Rc::new(RefCell::new(theme::snapshot())),
            heights: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// 深浅主题 / 系统字体 / 阴影开关变化时，热更新当前栈窗口
    pub fn apply_theme(&self, snap: &ThemeSnapshot) {
        *self.theme.borrow_mut() = snap.clone();
        let st = self.state.borrow();
        if let Some(rt) = st.runtime.as_ref() {
            theme::apply_to_toast(&rt.win, snap);
        }
    }

    /// 设置窗口点击「应用 / 保存」后热更新卡片宽度、圆角、上限、动画与堆叠策略
    pub fn update_settings(&self, new_settings: ToastSettings) {
        {
            let mut st = self.state.borrow_mut();
            let now = Instant::now();
            let max_cards = new_settings.max_stacked_toasts.clamp(1, 8);
            loop {
                let active_count = st.items.iter().filter(|i| !i.exiting && !i.sticky).count()
                    + st.items.iter().filter(|i| !i.exiting && i.sticky).count();
                if active_count <= max_cards {
                    break;
                }
                let victim = st
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| !i.exiting && !i.sticky)
                    .min_by_key(|(_, i)| i.seq)
                    .or_else(|| {
                        st.items
                            .iter()
                            .enumerate()
                            .filter(|(_, i)| !i.exiting)
                            .min_by_key(|(_, i)| i.seq)
                    })
                    .map(|(idx, _)| idx);
                let Some(idx) = victim else { break };
                let now = now;
                begin_exit(&mut st.items[idx], now);
                write_row(&st, idx);
            }
            if let Some(rt) = st.runtime.as_ref() {
                rt.win.set_card_radius(new_settings.corner_radius.max(0) as f32);
                rt.win
                    .set_animations_enabled(!new_settings.disable_animations);
            }
            *self.settings.borrow_mut() = new_settings;
            relayout(&mut st, &self.settings.borrow(), Instant::now());
        }
    }

    #[allow(dead_code)]
    pub fn active_count(&self) -> usize {
        self.state.borrow().items.iter().filter(|i| !i.exiting).count()
    }

    pub fn drain_actions(&self) -> Vec<ToastPayload> {
        std::mem::take(&mut self.state.borrow_mut().actions)
    }

    pub fn show(&self, title: &str, body: &str, badge: &str, duration_ms: u64) {
        self.show_with(
            title,
            body,
            icon_for_badge(badge),
            duration_ms,
            0,
            ToastOptions::default(),
        );
    }

    pub fn show_actionable(
        &self,
        title: &str,
        body: &str,
        badge: &str,
        duration_ms: u64,
        payload: ToastPayload,
    ) {
        self.show_with(
            title,
            body,
            icon_for_badge(badge),
            duration_ms,
            0,
            ToastOptions {
                payload,
                ..Default::default()
            },
        );
    }

    pub fn show_toned(
        &self,
        title: &str,
        body: &str,
        icon: &str,
        duration_ms: u64,
        tone: i32,
    ) {
        self.show_with(
            title,
            body,
            icon,
            duration_ms,
            tone,
            ToastOptions::default(),
        );
    }

    /// 同类状态卡片原地替换入口（例如 scrcpy 显隐状态统一 replace_key = "scrcpy_state"）
    pub fn show_keyed(
        &self,
        title: &str,
        body: &str,
        icon: &str,
        duration_ms: u64,
        tone: i32,
        replace_key: &str,
        sticky: bool,
        loading: bool,
        show_progress: bool,
    ) {
        self.show_with(
            title,
            body,
            icon,
            duration_ms,
            tone,
            ToastOptions {
                replace_key: Some(replace_key.to_string()),
                sticky,
                loading,
                show_progress,
                ..Default::default()
            },
        );
    }

    pub fn show_with(
        &self,
        title: &str,
        body: &str,
        icon: &str,
        duration_ms: u64,
        tone: i32,
        opts: ToastOptions,
    ) {
        let settings = self.settings.borrow().clone();
        let theme_snap = self.theme.borrow().clone();
        let mut st = self.state.borrow_mut();
        let now = Instant::now();
        if st.runtime.is_none() {
            match create_runtime(
                Rc::clone(&self.state),
                Rc::clone(&self.heights),
                &theme_snap,
                &settings,
            ) {
                Ok(rt) => st.runtime = Some(rt),
                Err(_) => return,
            }
        }

        // 1. replace_key：队列中已有相同 key 的未退出卡片 → 原地更新标题/正文并重置倒计时
        if settings.replace_same_key_toast {
            if let Some(key) = opts.replace_key.as_deref().filter(|k| !k.is_empty()) {
                if let Some(idx) = st
                    .items
                    .iter()
                    .position(|it| !it.exiting && it.replace_key.as_deref() == Some(key))
                {
                    let item = &mut st.items[idx];
                    item.title = title.to_string();
                    item.body = body.to_string();
                    item.icon = icon.to_string();
                    item.tone = tone;
                    item.loading = opts.loading;
                    item.show_progress = opts.show_progress;
                    item.sticky = opts.sticky;
                    item.payload = opts.payload;
                    item.remaining_ms = if opts.loading {
                        0.0
                    } else {
                        duration_ms.max(300) as f64
                    };
                    item.dismiss_requested = false;
                    item.action_requested = false;
                    let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
                    item.height_log = estimate_card_height(
                        &item.title,
                        &item.body,
                        visual_w,
                        item.loading,
                        item.show_progress,
                    );
                    write_row(&st, idx);
                    relayout(&mut st, &settings, now);
                    ensure_timer(self, &mut st);
                    return;
                }
            }
        }

        // 2. 分配稳定 slot（行常驻于固定模型中，避免 Repeater 移位造成内容错配）
        let used_slots: Vec<usize> = st.items.iter().map(|i| i.slot).collect();
        let mut slot = (0..SLOT_COUNT).find(|s| !used_slots.contains(s));
        if slot.is_none() {
            // 槽位耗尽：强制移除最早的退出卡片
            if let Some(idx) = st
                .items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.exiting)
                .min_by_key(|(_, i)| i.seq)
                .map(|(i, _)| i)
            {
                let removed = st.items.remove(idx);
                deactivate_row(&st, removed.slot);
                slot = Some(removed.slot);
            } else {
                let idx = st
                    .items
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, i)| i.seq)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let removed = st.items.remove(idx);
                deactivate_row(&st, removed.slot);
                slot = Some(removed.slot);
            }
        }
        let Some(slot) = slot else { return };

        st.next_id += 1;
        st.next_seq += 1;
        let id = st.next_id;
        let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
        let height = estimate_card_height(title, body, visual_w, opts.loading, opts.show_progress);
        let duration = if opts.loading {
            0.0
        } else {
            duration_ms.max(600) as f64
        };
        let item = ToastItem {
            id,
            slot,
            seq: st.next_seq,
            title: title.to_string(),
            body: body.to_string(),
            icon: icon.to_string(),
            tone,
            sticky: opts.sticky,
            loading: opts.loading,
            show_progress: opts.show_progress,
            replace_key: opts.replace_key.filter(|k| !k.is_empty()),
            payload: opts.payload,
            remaining_ms: duration,
            exiting: false,
            exit_due: None,
            entered: false,
            hovered: false,
            height_log: height,
            model_y: 0.0,
            target_y: 0.0,
            animate_y: true,
            action_requested: false,
            dismiss_requested: false,
        };
        st.items.push(item);
        let idx = st.items.len() - 1;

        // 3. 超出上限：淘汰最早的非 sticky 卡片（常驻卡片不被普通通知顶走）
        let max_cards = settings.max_stacked_toasts.clamp(1, 8);
        loop {
            let active = st.items.iter().filter(|i| !i.exiting).count();
            if active <= max_cards {
                break;
            }
            let victim = st
                .items
                .iter()
                .enumerate()
                .filter(|(_, i)| !i.exiting && !i.sticky && i.id != id)
                .min_by_key(|(_, i)| i.seq)
                .or_else(|| {
                    st.items
                        .iter()
                        .enumerate()
                        .filter(|(_, i)| !i.exiting && i.id != id)
                        .min_by_key(|(_, i)| i.seq)
                })
                .map(|(i, _)| i);
            let Some(v) = victim else { break };
            begin_exit(&mut st.items[v], now);
            write_row(&st, v);
        }

        st.work_area = Some(screen_work_area());
        st.pending_enter.push(id);
        // 初始 y 先用当前窗口坐标系（若窗口已显示则保持旧屏幕位置，随后 tick 动画到目标）
        if st.win_shown {
            st.items[idx].model_y = st.items[idx].target_y;
        }
        write_row(&st, idx);
        relayout(&mut st, &settings, now);
        ensure_timer(self, &mut st);
    }

    /// `--send` 等异步发送完成：原地更新同 replace_key 卡片为成功/失败态并开始倒计时
    pub fn finish_by_key(
        &self,
        key: &str,
        title: &str,
        body: &str,
        icon: &str,
        tone: i32,
        duration_ms: u64,
    ) {
        let settings = self.settings.borrow().clone();
        let mut st = self.state.borrow_mut();
        let now = Instant::now();
        if let Some(idx) = st
            .items
            .iter()
            .position(|it| !it.exiting && it.replace_key.as_deref() == Some(key))
        {
            let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
            let item = &mut st.items[idx];
            item.title = title.to_string();
            item.body = body.to_string();
            item.icon = icon.to_string();
            item.tone = tone;
            item.loading = false;
            item.show_progress = false;
            item.remaining_ms = duration_ms.max(300) as f64;
            item.height_log = estimate_card_height(&item.title, &item.body, visual_w, false, false);
            write_row(&st, idx);
            relayout(&mut st, &settings, now);
            ensure_timer(self, &mut st);
        } else {
            drop(st);
            self.show_toned(title, body, icon, duration_ms, tone);
        }
    }
}

fn ensure_timer(mgr: &ToastManager, st: &mut StackState) {
    if st.runtime.is_some() && !mgr.timer_running.replace(true) {
        mgr.timer.stop();
        let state = Rc::clone(&mgr.state);
        let settings = Rc::clone(&mgr.settings);
        let timer = Rc::clone(&mgr.timer);
        let running = Rc::clone(&mgr.timer_running);
        let heights = Rc::clone(&mgr.heights);
        mgr.timer.start(
            TimerMode::Repeated,
            Duration::from_millis(TICK_MS),
            move || tick(&state, &settings, &timer, &running, &heights),
        );
    }
}

fn create_runtime(
    state: Rc<RefCell<StackState>>,
    heights: Rc<RefCell<Vec<(i32, f32)>>>,
    theme_snap: &ThemeSnapshot,
    settings: &ToastSettings,
) -> Result<ToastRuntime, slint::PlatformError> {
    let win = ToastStackWindow::new()?;
    let model = Rc::new(VecModel::from(empty_rows()));
    win.set_cards(ModelRc::new(model.clone()));
    win.set_card_width(settings.visual_width_px.clamp(280.0, 640.0));
    win.set_stack_height(0.0);
    win.set_card_radius(settings.corner_radius.max(0) as f32);
    win.set_animations_enabled(!settings.disable_animations);
    theme::apply_to_toast(&win, theme_snap);

    {
        let state = Rc::clone(&state);
        win.on_card_clicked(move |id| {
            if let Ok(mut st) = state.try_borrow_mut() {
                if let Some(item) = st.items.iter_mut().find(|i| i.id as i32 == id && !i.exiting) {
                    item.action_requested = true;
                    item.dismiss_requested = true;
                }
            }
        });
    }
    {
        let state = Rc::clone(&state);
        win.on_card_dismissed(move |id| {
            if let Ok(mut st) = state.try_borrow_mut() {
                if let Some(item) = st.items.iter_mut().find(|i| i.id as i32 == id && !i.exiting) {
                    item.dismiss_requested = true;
                }
            }
        });
    }
    {
        let heights = Rc::clone(&heights);
        win.on_card_height_changed(move |id, h| {
            if h.is_finite() && h > 10.0 {
                heights.borrow_mut().push((id, h));
            }
        });
    }
    Ok(ToastRuntime { win, model })
}

fn empty_rows() -> Vec<ToastCard> {
    (0..SLOT_COUNT)
        .map(|_| ToastCard {
            id: -1,
            active: false,
            entered: false,
            exiting: false,
            hovered: false,
            loading: false,
            show_progress: false,
            tone: 0,
            icon: Default::default(),
            title: Default::default(),
            body: Default::default(),
            card_y: 0.0,
            card_height: 0.0,
            animate_y: false,
        })
        .collect()
}

fn row_data(item: &ToastItem) -> ToastCard {
    ToastCard {
        id: item.id as i32,
        active: true,
        entered: item.entered,
        exiting: item.exiting,
        hovered: item.hovered,
        loading: item.loading,
        show_progress: item.show_progress,
        tone: item.tone,
        icon: item.icon.as_str().into(),
        title: item.title.as_str().into(),
        body: item.body.as_str().into(),
        card_y: item.model_y,
        card_height: item.height_log,
        animate_y: item.animate_y,
    }
}

fn write_row(st: &StackState, item_idx: usize) {
    let Some(rt) = st.runtime.as_ref() else {
        return;
    };
    let Some(item) = st.items.get(item_idx) else {
        return;
    };
    if item.slot < SLOT_COUNT {
        rt.model.set_row_data(item.slot, row_data(item));
    }
}

fn deactivate_row(st: &StackState, slot: usize) {
    let Some(rt) = st.runtime.as_ref() else {
        return;
    };
    if slot < SLOT_COUNT {
        rt.model.set_row_data(
            slot,
            ToastCard {
                id: -1,
                active: false,
                entered: false,
                exiting: false,
                hovered: false,
                loading: false,
                show_progress: false,
                tone: 0,
                icon: Default::default(),
                title: Default::default(),
                body: Default::default(),
                card_y: 0.0,
                card_height: 0.0,
                animate_y: false,
            },
        );
    }
}

fn estimate_card_height(
    _title: &str,
    body: &str,
    visual_w: f32,
    _loading: bool,
    show_progress: bool,
) -> f32 {
    let text_width = (visual_w - 104.0).max(60.0);
    let mut lines = 1usize;
    let mut width = 0.0f32;
    for ch in body.chars() {
        if ch == '\n' {
            if lines < 2 {
                lines += 1;
                width = 0.0;
            }
            continue;
        }
        let char_w = if ch.is_ascii() { 6.8 } else { 12.2 };
        if width + char_w > text_width && lines < 2 {
            lines += 1;
            width = char_w;
        } else {
            width += char_w;
        }
    }
    let text_h = 20.0 + if body.trim().is_empty() { 0.0 } else { 4.0 + lines as f32 * 16.0 };
    let content_h = text_h.max(36.0);
    let mut h = 24.0 + content_h;
    if show_progress {
        h += 12.0;
    }
    h.max(68.0)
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

fn begin_exit(item: &mut ToastItem, now: Instant) {
    if item.exiting {
        return;
    }
    item.exiting = true;
    item.exit_due = Some(now + Duration::from_millis(EXIT_MS));
    item.remaining_ms = 0.0;
    item.dismiss_requested = false;
    item.action_requested = false;
}

#[derive(Debug, Clone)]
struct CardPlan {
    targets: Vec<(u64, f32)>, // id -> window-local logical y
    win_x: f32,
    win_y: f32,
    win_w: f32,
    win_h: f32,
    scale: f32,
}

fn compute_plan(
    st: &StackState,
    settings: &ToastSettings,
    work: WorkArea,
    scale: f32,
) -> CardPlan {
    let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
    let win_w = visual_w + MARGIN * 2.0;
    let gap = settings.toast_gap_px.max(0) as f32;
    let n = st.items.len();
    let total_h: f32 = st.items.iter().map(|i| i.height_log).sum::<f32>()
        + if n > 1 { gap * (n as f32 - 1.0) } else { 0.0 };
    let win_h = total_h + MARGIN * 2.0;

    let pos = settings.card_position.to_ascii_lowercase();
    let anchor_top = pos.contains("top");
    let anchor_left = pos.contains("left");

    let wl = work.left as f32 / scale;
    let wt = work.top as f32 / scale;
    let wr = work.right as f32 / scale;
    let wb = work.bottom as f32 / scale;
    let edge = settings.edge_offset_px.max(0) as f32;

    let x_raw = if anchor_left {
        wl + edge - MARGIN
    } else {
        wr - edge - visual_w - MARGIN
    };
    let win_x = x_raw.clamp(wl, (wr - win_w).max(wl));
    let win_y = if anchor_top {
        let raw = wt + settings.top_offset_px.max(0) as f32 - MARGIN;
        let y = raw.max(wt);
        y.min((wb - win_h).max(wt))
    } else {
        let bottom = (wb - edge + MARGIN).min(wb);
        let y = bottom - win_h;
        y.max(wt)
    };

    let pin_sticky = settings.pin_sticky_toast_bottom;
    let mut targets: Vec<(u64, f32)> = Vec::with_capacity(n);
    if anchor_top {
        let mut order: Vec<usize> = (0..n).collect();
        if pin_sticky {
            order.sort_by_key(|&i| {
                let it = &st.items[i];
                if it.sticky { (1u8, it.seq as i64) } else { (0u8, -(it.seq as i64)) }
            });
        } else {
            order.sort_by_key(|&i| std::cmp::Reverse(st.items[i].seq));
        }
        let mut cursor = MARGIN;
        for i in order {
            let it = &st.items[i];
            targets.push((it.id, cursor));
            cursor += it.height_log + gap;
        }
    } else {
        let mut order: Vec<usize> = (0..n).collect();
        if pin_sticky {
            // 底部自下而上：sticky 按先后（最早的贴底），然后普通卡片最新贴正常区底部、更早的在上方
            order.sort_by_key(|&i| {
                let it = &st.items[i];
                if it.sticky { (0u8, it.seq as i64) } else { (1u8, -(it.seq as i64)) }
            });
        } else {
            order.sort_by_key(|&i| std::cmp::Reverse(st.items[i].seq));
        }
        let mut cursor = win_h - MARGIN;
        for i in order {
            let it = &st.items[i];
            let y = cursor - it.height_log;
            targets.push((it.id, y));
            cursor = y - gap;
        }
    }
    CardPlan {
        targets,
        win_x,
        win_y,
        win_w,
        win_h,
        scale,
    }
}

fn apply_window_geometry(rt: &ToastRuntime, plan: &CardPlan, settings: &ToastSettings) {
    let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
    rt.win.set_card_width(visual_w);
    rt.win.set_stack_height((plan.win_h - MARGIN * 2.0).max(0.0));
    rt.win.window().set_size(LogicalSize::new(plan.win_w, plan.win_h));
    let px = (plan.win_x * plan.scale).round() as i32;
    let py = (plan.win_y * plan.scale).round() as i32;
    rt.win.window().set_position(PhysicalPosition::new(px, py));
    if !rt.win.window().is_visible() {
        let _ = rt.win.show();
    }
    theme::apply_no_activate_tool_window(&rt.win);
}

/// 统一重排：窗口仅在几何需要变化时移动/调整一次；动画期间卡片 y 由 Slint animate 完成。
fn relayout(st: &mut StackState, settings: &ToastSettings, now: Instant) {
    if st.items.is_empty() || st.runtime.is_none() {
        return;
    }
    let Some(work) = st.work_area else { return };
    let scale = st
        .runtime
        .as_ref()
        .map(|rt| rt.win.window().scale_factor().max(0.5))
        .unwrap_or(1.0);
    let mut plan = compute_plan(st, settings, work, scale);

    if !st.win_shown {
        // 首次显示：几何、模型初始态在 show 前置好，进入下一 tick 再置 entered=true 触发弹出动画
        if let Some(rt) = st.runtime.as_ref() {
            apply_window_geometry(rt, &plan, settings);
            // 原生窗口创建后读取真实 DPI scale（无窗口时可能仍为 1.0），必要时按真实缩放重算一次
            let actual_scale = rt.win.window().scale_factor().max(0.5);
            if (actual_scale - scale).abs() > 0.01 {
                plan = compute_plan(st, settings, work, actual_scale);
                apply_window_geometry(rt, &plan, settings);
            }
        }
        let plan_map: HashMap<u64, f32> = plan.targets.iter().copied().collect();
        for idx in 0..st.items.len() {
            let target = plan_map.get(&st.items[idx].id).copied().unwrap_or(MARGIN);
            let item = &mut st.items[idx];
            item.target_y = target;
            item.model_y = target;
            item.animate_y = true;
            if item.entered {
                item.entered = false;
                if !st.pending_enter.contains(&item.id) {
                    st.pending_enter.push(item.id);
                }
            }
            write_row(st, idx);
        }
        st.win_shown = true;
        st.win_x = plan.win_x;
        st.win_y = plan.win_y;
        st.win_w = plan.win_w;
        st.win_h = plan.win_h;
        st.win_scale = plan.scale;
        st.pending_shrink_due = None;
        return;
    }

    let plan_map: HashMap<u64, f32> = plan.targets.iter().copied().collect();
    let shrink = plan.win_h < st.win_h - 0.5;
    let geometry_changed = (plan.win_h - st.win_h).abs() > 0.5
        || (plan.win_w - st.win_w).abs() > 0.5
        || (plan.win_y - st.win_y).abs() > 0.5
        || (plan.win_x - st.win_x).abs() > 0.5
        || (scale - st.win_scale).abs() > 0.01;

    if shrink {
        // 缩小窗口：先保持旧窗口几何（避免顶部卡片被瞬间裁切），所有剩余卡片按目标屏幕位置在旧窗口内滑行；
        // 稳定 340ms 后再一次性收缩窗口并同步平移模型 y（屏幕位置不变）。
        for idx in 0..st.items.len() {
            let final_local = plan_map.get(&st.items[idx].id).copied().unwrap_or(MARGIN);
            let target_local = plan.win_y + final_local - st.win_y;
            let item = &mut st.items[idx];
            item.target_y = target_local;
            if (item.model_y - target_local).abs() > 0.3 {
                item.model_y = target_local;
                item.animate_y = true;
                write_row(st, idx);
            } else if !item.animate_y {
                item.model_y = target_local;
                item.animate_y = true;
                write_row(st, idx);
            }
        }
        st.pending_shrink_due = Some(now + Duration::from_millis(SHRINK_SETTLE_MS));
        st.pending_targets = false;
        return;
    }

    if geometry_changed {
        // 增大/平移窗口：立即一次性调整窗口，旧卡片先以「旧屏幕位置 - 新窗口顶」作为 y 起点，
        // 下一 tick 切回目标局部 y，由 Slint animate 平滑滑入新槽位（无瞬移、无裁切）。
        st.pending_shrink_due = None;
        let scale_changed = (scale - st.win_scale).abs() > 0.01;
        for idx in 0..st.items.len() {
            let target = plan_map.get(&st.items[idx].id).copied().unwrap_or(MARGIN);
            let old_screen = st.win_y + st.items[idx].model_y;
            let initial_local = old_screen - plan.win_y;
            let item = &mut st.items[idx];
            item.target_y = target;
            // DPI 切换时局部坐标体系变化，直接吸附到新目标避免跨缩放错位
            item.model_y = if item.entered && !scale_changed { initial_local } else { target };
            item.animate_y = false;
            write_row(st, idx);
        }
        if let Some(rt) = st.runtime.as_ref() {
            apply_window_geometry(rt, &plan, settings);
        }
        st.win_x = plan.win_x;
        st.win_y = plan.win_y;
        st.win_w = plan.win_w;
        st.win_h = plan.win_h;
        st.win_scale = scale;
        st.pending_targets = true;
        return;
    }

    // 几何未变：仅更新目标 y（如 replace_key 原地更新导致高度变化但窗口高度不变）
    st.pending_shrink_due = None;
    for idx in 0..st.items.len() {
        let target = plan_map.get(&st.items[idx].id).copied().unwrap_or(MARGIN);
        let item = &mut st.items[idx];
        item.target_y = target;
        if (item.model_y - target).abs() > 0.3 || !item.animate_y {
            item.model_y = target;
            item.animate_y = true;
            write_row(st, idx);
        }
    }
}

fn finalize_shrink(st: &mut StackState, settings: &ToastSettings, now: Instant) {
    let Some(work) = st.work_area else { return };
    let Some(rt) = st.runtime.as_ref() else { return };
    let scale = rt.win.window().scale_factor().max(0.5);
    let plan = compute_plan(st, settings, work, scale);
    if plan.win_h >= st.win_h - 0.5 {
        st.pending_shrink_due = None;
        return;
    }
    let plan_map: HashMap<u64, f32> = plan.targets.iter().copied().collect();
    if let Some(rt) = st.runtime.as_ref() {
        apply_window_geometry(rt, &plan, settings);
    }
    // 窗口几何变更与模型 y 同步平移，屏幕绝对位置不变
    for idx in 0..st.items.len() {
        let target = plan_map.get(&st.items[idx].id).copied().unwrap_or(MARGIN);
        let item = &mut st.items[idx];
        item.target_y = target;
        item.model_y = target;
        item.animate_y = false;
        write_row(st, idx);
    }
    st.win_x = plan.win_x;
    st.win_y = plan.win_y;
    st.win_w = plan.win_w;
    st.win_h = plan.win_h;
    st.win_scale = scale;
    st.pending_shrink_due = None;
    let _ = now;
}

fn tick(
    state: &Rc<RefCell<StackState>>,
    settings: &Rc<RefCell<ToastSettings>>,
    timer: &Rc<Timer>,
    timer_running: &Rc<Cell<bool>>,
    heights: &Rc<RefCell<Vec<(i32, f32)>>>,
) {
    let settings = settings.borrow().clone();
    let mut st = state.borrow_mut();
    if st.runtime.is_none() {
        timer.stop();
        timer_running.set(false);
        return;
    }
    let now = Instant::now();
    let dt = st
        .last_tick
        .map(|t| now.saturating_duration_since(t).as_secs_f64() * 1000.0)
        .unwrap_or(TICK_MS as f64)
        .clamp(0.0, 100.0);
    st.last_tick = Some(now);

    // 0. 消费 Slint 实测卡片高度（卡片正文换行 / 进度条导致高度变化）
    let reported = std::mem::take(&mut *heights.borrow_mut());
    let mut heights_changed = false;
    for (id, h) in reported {
        if let Some(item) = st.items.iter_mut().find(|i| i.id as i32 == id) {
            if (item.height_log - h).abs() > 0.5 {
                item.height_log = h;
                heights_changed = true;
            }
        }
    }
    if heights_changed {
        relayout(&mut st, &settings, now);
    }

    // 1. 回收退出动画到期的卡片
    let mut removed_any = false;
    let mut i = 0usize;
    while i < st.items.len() {
        let due = st.items[i]
            .exiting
            .then_some(st.items[i].exit_due)
            .flatten()
            .map(|d| d <= now)
            .unwrap_or(false);
        if due {
            let removed = st.items.remove(i);
            deactivate_row(&st, removed.slot);
            removed_any = true;
        } else {
            i += 1;
        }
    }
    if removed_any {
        relayout(&mut st, &settings, now);
    }

    // 2. 点击动作 / 关闭按钮 → 播放退出动画并记录动作
    let mut any_exit_started = false;
    for idx in 0..st.items.len() {
        if st.items[idx].exiting {
            continue;
        }
        if st.items[idx].action_requested {
            st.items[idx].action_requested = false;
            let payload = st.items[idx].payload.clone();
            if !payload.kind.is_empty() {
                st.actions.push(payload);
            }
            begin_exit(&mut st.items[idx], now);
            write_row(&st, idx);
            any_exit_started = true;
        } else if st.items[idx].dismiss_requested {
            st.items[idx].dismiss_requested = false;
            begin_exit(&mut st.items[idx], now);
            write_row(&st, idx);
            any_exit_started = true;
        }
    }
    let _ = any_exit_started;

    // 3. 空栈：销毁 Slint 窗口并回收工作集
    if st.items.is_empty() {
        let rt = st.runtime.take();
        st.win_shown = false;
        st.work_area = None;
        st.hovered = false;
        st.pending_targets = false;
        st.pending_enter.clear();
        st.pending_shrink_due = None;
        st.last_tick = None;
        st.win_h = 0.0;
        st.win_w = 0.0;
        st.win_x = 0.0;
        st.win_y = 0.0;
        drop(st);
        if let Some(rt) = rt {
            let _ = rt.win.hide();
            drop(rt);
        }
        timer.stop();
        timer_running.set(false);
        theme::trim_working_set();
        return;
    }

    // 4. 悬停检测（单窗口：指针位于窗口可见卡片区域 → 暂停全部倒计时并抬升 hover 阴影）
    st.cursor = cursor_position();
    st.refresh_ticks = st.refresh_ticks.wrapping_add(1);
    if st.refresh_ticks % 50 == 0 {
        st.work_area = Some(screen_work_area());
    }
    let hovered = match (st.cursor, st.runtime.as_ref(), st.work_area) {
        (Some((cx, cy)), Some(rt), Some(_)) => {
            let scale = rt.win.window().scale_factor().max(0.5);
            let left = (st.win_x * scale).round() as i32;
            let top = (st.win_y * scale).round() as i32;
            let width = ((settings.visual_width_px.clamp(280.0, 640.0) + MARGIN * 2.0) * scale).round() as i32;
            let height = (st.win_h * scale).round() as i32;
            cx >= left - 2 && cx < left + width + 2 && cy >= top - 2 && cy < top + height + 2
        }
        _ => false,
    };
    if hovered != st.hovered {
        st.hovered = hovered;
        for idx in 0..st.items.len() {
            st.items[idx].hovered = hovered && !st.items[idx].exiting;
            write_row(&st, idx);
        }
    }

    // 5. 应用上一 tick 挂起的几何连续性起点 → 目标 y / 新卡片 entered=true
    if st.pending_targets {
        st.pending_targets = false;
        for idx in 0..st.items.len() {
            let item = &mut st.items[idx];
            if (item.model_y - item.target_y).abs() > 0.3 || !item.animate_y {
                item.model_y = item.target_y;
                item.animate_y = true;
                write_row(&st, idx);
            }
        }
    }
    if !st.pending_enter.is_empty() {
        let ids = std::mem::take(&mut st.pending_enter);
        for idx in 0..st.items.len() {
            if ids.contains(&st.items[idx].id) && !st.items[idx].entered {
                st.items[idx].entered = true;
                write_row(&st, idx);
            }
        }
    }

    // 6. 延迟收缩窗口（等让位动画结束后一次性收口，并同步平移局部 y，屏幕位置不变）
    if let Some(due) = st.pending_shrink_due {
        if due <= now {
            finalize_shrink(&mut st, &settings, now);
        }
    }

    // 7. 倒计时（悬停暂停；sticky 加载中不自动消失；完成后的 sticky 卡片保持槽位倒计时）
    if !hovered {
        let mut idx = 0usize;
        let mut changed_exit = false;
        while idx < st.items.len() {
            let item = &mut st.items[idx];
            if !item.exiting && !item.loading && item.remaining_ms > 0.0 {
                item.remaining_ms -= dt;
                if item.remaining_ms <= 0.0 {
                    begin_exit(item, now);
                    write_row(&st, idx);
                    changed_exit = true;
                }
            }
            idx += 1;
        }
        if changed_exit {
            relayout(&mut st, &settings, now);
        }
    }

    // 8. 工作区变化（屏幕/DPI 切换）每 50 tick 重新读取，必要时重排
    if st.refresh_ticks % 50 == 0 {
        let old = st.work_area;
        st.work_area = Some(screen_work_area());
        if old.map(|w| (w.left, w.top, w.right, w.bottom))
            != st.work_area.map(|w| (w.left, w.top, w.right, w.bottom))
        {
            relayout(&mut st, &settings, now);
        }
    }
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

/// 当前鼠标所在显示器（MONITOR_DEFAULTTONEAREST，退回主屏）的可用工作区 rcWork，
/// 避开任务栏与停靠的 AppBar；失败时退回 SPI_GETWORKAREA。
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
    fn estimate_height_grows_for_two_lines_and_progress() {
        let one = estimate_card_height("t", "short", 360.0, false, false);
        let two = estimate_card_height("t", "这是一段非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常长的正文内容", 360.0, false, false);
        let loading = estimate_card_height("发送中", "file.png (120 KB)", 360.0, true, true);
        assert!(one >= 68.0);
        assert!(two >= one);
        assert!(loading > one);
    }
}

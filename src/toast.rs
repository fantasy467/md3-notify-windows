// MD3 单窗口通知卡片栈（固定 8 个常驻槽位 + Rust 显式指数阻尼逐帧驱动）：
// - 同一个透明无框 ToastStackWindow 内固定声明 8 个 ToastSlotCard，绝不使用 for / VecModel 动态增删
//   或下标重排；窗口尺寸按最大堆叠高度固定，动画期间绝不移动/缩放 Win32 窗口句柄，空区域点击穿透；
// - 每张卡片由 Rust 持久化 id / slot / target_y / current_y / target_opacity / current_opacity，
//   Slint 槽位只做 y: current-y * 1px、opacity: current-opacity 的直接绑定（不叠加隐式 animate）；
// - 入场：分配空闲槽位后写初始态 current_y = target_y + 16.0、current_opacity = 0.0，再启动 8ms Timer；
// - 上推：仅更新已有槽位 target_y（sticky 固定最底，普通区在最上方按最新在下排列），绝不重置 current_y；
// - 退场：exiting=true、target_opacity=0、target_y -= 14.0，待 current_opacity <= 0.02 后回收槽位；
// - 每 tick 用真实 Instant dt 计算 factor = 1 - exp(-dt * k)（y k=12 / opacity k=16）；
//   全部槽位收敛后立即停止 8ms 动画定时器；另用低频 housekeeping 处理倒计时、悬停、内容交换与高度回报，
//   没有可见槽位时停止全部定时器、隐藏窗口并回收冷工作集。

use crate::theme::{self, ThemeSnapshot};
use crate::toast_ui::{ToastSlotInfo, ToastStackWindow};
use slint::{ComponentHandle, LogicalSize, PhysicalPosition, SharedString, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const MARGIN: f32 = 16.0;
const TICK_MS: u64 = 8;
const HOUSE_MS: u64 = 40;
const SWAP_MS: u64 = 110;
const SLOT_COUNT: usize = 8;
/// 预留单张卡片高度的逻辑像素上限（窗口高度按最大堆叠数固定，长手机通知不再局限 2 行）。
const MAX_CARD_HEIGHT_LOGICAL: f32 = 220.0;
/// 新卡入场上滑距离 = 底部阴影安全边距 16px：卡片最终位置保持尽可能低（距工作区底边 16px），
/// 起步位置正好落在窗口底边，完整卡片不被裁切，同时保留清晰的自下而上滑入 + 淡入动画。
const ENTER_OFFSET: f32 = MARGIN;
/// 底部对齐时在最终卡片下方预留的入场滑行跑道（与阴影安全边距等宽，不额外抬高卡片最终位置）。
const BOTTOM_ENTER_RUNWAY: f32 = MARGIN;
/// 卡片间有效间距上限（逻辑像素）；旧配置里的 8/10px 自动收紧到 4px，无需改配置。
const MAX_CARD_GAP: f32 = 4.0;
const EXIT_LIFT: f32 = 14.0;
const Y_STIFFNESS: f32 = 12.0;
const OPACITY_STIFFNESS: f32 = 16.0;
const Y_EPSILON: f32 = 0.5;
const OPACITY_EPSILON: f32 = 0.01;
const RETIRE_OPACITY: f32 = 0.02;

#[derive(Debug, Clone, Default)]
pub struct ToastPayload {
    pub kind: String,
    pub target_path: Option<String>,
    pub full_text: Option<String>,
    pub source: String,
    /// KDE 通知按钮动作/回复所需的来源设备与通知元数据（其他卡片留空）
    pub device_id: Option<String>,
    pub notification_id: Option<String>,
    pub request_reply_id: Option<String>,
    pub actions: Vec<String>,
    /// 用户点了哪个动作按钮（0/1=通知动作，2=回复）；None 表示点击卡片主体
    pub action_index: Option<usize>,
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
    pub notif_font_size_px: i32,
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

#[derive(Debug, Clone, Default)]
pub struct ToastOptions {
    pub replace_key: Option<String>,
    pub sticky: bool,
    pub loading: bool,
    pub show_progress: bool,
    pub payload: ToastPayload,
}

#[derive(Debug, Clone)]
struct PendingContent {
    title: String,
    body: String,
    icon: String,
    tone: i32,
    loading: bool,
    show_progress: bool,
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
    content_visible: bool,
    pending_content: Option<PendingContent>,
    swap_due: Option<Instant>,
    replace_key: Option<String>,
    payload: ToastPayload,
    remaining_ms: f64,
    exiting: bool,
    hovered: bool,
    height_log: f32,
    /// replace_key 两态卡片已显示态的实际高度下限：切换内容变短时不缩小，避免卡片矩形/位置跳动。
    locked_height: f32,
    current_y: f32,
    target_y: f32,
    current_opacity: f32,
    target_opacity: f32,
    initialized: bool,
    action_requested: bool,
    dismiss_requested: bool,
    button_action: Option<usize>,
}

struct ToastRuntime {
    win: ToastStackWindow,
    hit_test_installed: bool,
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
    last_anim_tick: Option<Instant>,
    last_house_tick: Option<Instant>,
}

pub struct ToastManager {
    state: Rc<RefCell<StackState>>,
    anim_timer: Rc<Timer>,
    anim_running: Rc<Cell<bool>>,
    house_timer: Rc<Timer>,
    house_running: Rc<Cell<bool>>,
    settings: Rc<RefCell<ToastSettings>>,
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
            last_anim_tick: None,
            last_house_tick: None,
        }));
        Self {
            state,
            anim_timer: Rc::new(Timer::default()),
            anim_running: Rc::new(Cell::new(false)),
            house_timer: Rc::new(Timer::default()),
            house_running: Rc::new(Cell::new(false)),
            settings: Rc::new(RefCell::new(settings)),
            theme: Rc::new(RefCell::new(theme::snapshot())),
            heights: Rc::new(RefCell::new(Vec::new())),
        }
    }

    pub fn apply_theme(&self, snap: &ThemeSnapshot) {
        *self.theme.borrow_mut() = snap.clone();
        let st = self.state.borrow();
        if let Some(rt) = st.runtime.as_ref() {
            theme::apply_to_toast(&rt.win, snap);
        }
    }

    pub fn update_settings(&self, new_settings: ToastSettings) {
        let mut st = self.state.borrow_mut();
        let max_cards = new_settings.max_stacked_toasts.clamp(1, SLOT_COUNT);
        loop {
            let active = st.items.iter().filter(|i| !i.exiting).count();
            if active <= max_cards {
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
            begin_exit(&mut st.items[idx]);
            write_slot_full(&st, idx);
        }
        if let Some(rt) = st.runtime.as_ref() {
            rt.win
                .set_card_radius(new_settings.corner_radius.max(0) as f32);
            rt.win
                .set_font_scale(new_settings.notif_font_size_px.clamp(10, 24) as f32 / 12.0);
            rt.win
                .set_animations_enabled(!new_settings.disable_animations);
        }
        *self.settings.borrow_mut() = new_settings;
        let settings = self.settings.borrow().clone();
        if !st.items.is_empty() {
            relayout(&mut st, &settings);
            ensure_anim_if_needed(self, &mut st, &settings);
        }
    }

    #[allow(dead_code)]
    pub fn active_count(&self) -> usize {
        self.state
            .borrow()
            .items
            .iter()
            .filter(|i| !i.exiting)
            .count()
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

    pub fn show_toned(&self, title: &str, body: &str, icon: &str, duration_ms: u64, tone: i32) {
        self.show_with(
            title,
            body,
            icon,
            duration_ms,
            tone,
            ToastOptions::default(),
        );
    }

    #[allow(clippy::too_many_arguments)]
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
                Err(err) => {
                    log_line(&format!("ToastStackWindow 创建失败：{err}"));
                    return;
                }
            }
        }

        // 同类状态卡片原地替换（两态切换淡出 110ms → 更新 → 淡入）
        if settings.replace_same_key_toast {
            if let Some(key) = opts.replace_key.as_deref().filter(|k| !k.is_empty()) {
                if let Some(idx) = st
                    .items
                    .iter()
                    .position(|it| !it.exiting && it.replace_key.as_deref() == Some(key))
                {
                    let item = &mut st.items[idx];
                    item.sticky = opts.sticky;
                    item.payload = opts.payload;
                    item.remaining_ms = if opts.loading {
                        0.0
                    } else {
                        duration_ms.max(300) as f64
                    };
                    item.dismiss_requested = false;
                    item.action_requested = false;
                    item.pending_content = Some(PendingContent {
                        title: title.to_string(),
                        body: body.to_string(),
                        icon: icon.to_string(),
                        tone,
                        loading: opts.loading,
                        show_progress: opts.show_progress,
                    });
                    item.content_visible = false;
                    item.swap_due = Some(now + Duration::from_millis(SWAP_MS));
                    write_slot_full(&st, idx);
                    ensure_anim_timer(self, &mut st);
                    ensure_house_timer(self, &mut st);
                    return;
                }
            }
        }

        // 分配固定空闲槽位（8 个常驻槽位；极端情况下强制回收最旧槽位）
        let mut slot = (0..SLOT_COUNT).find(|s| !st.items.iter().any(|it| it.slot == *s));
        if slot.is_none() {
            let victim_idx = st
                .items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.exiting)
                .min_by_key(|(_, it)| it.seq)
                .or_else(|| st.items.iter().enumerate().min_by_key(|(_, it)| it.seq))
                .map(|(i, _)| i);
            if let Some(i) = victim_idx {
                let removed = st.items.remove(i);
                if let Some(rt) = st.runtime.as_ref() {
                    deactivate_slot_in_win(&rt.win, removed.slot);
                }
                slot = Some(removed.slot);
            }
        }
        let Some(slot) = slot else { return };

        st.next_id += 1;
        st.next_seq += 1;
        let id = st.next_id;
        let seq = st.next_seq;
        let height = estimate_card_height(
            body,
            settings.visual_width_px,
            opts.payload.kind == "notif",
            settings.notif_font_size_px,
        );
        let duration = if opts.loading {
            0.0
        } else {
            duration_ms.max(600) as f64
        };
        st.items.push(ToastItem {
            id,
            slot,
            seq,
            title: title.to_string(),
            body: body.to_string(),
            icon: icon.to_string(),
            tone,
            sticky: opts.sticky,
            loading: opts.loading,
            show_progress: opts.show_progress,
            content_visible: true,
            pending_content: None,
            swap_due: None,
            replace_key: opts.replace_key.filter(|k| !k.is_empty()),
            payload: opts.payload,
            remaining_ms: duration,
            exiting: false,
            hovered: false,
            height_log: height,
            locked_height: 0.0,
            current_y: 0.0,
            target_y: 0.0,
            current_opacity: 0.0,
            target_opacity: 1.0,
            initialized: false,
            action_requested: false,
            dismiss_requested: false,
            button_action: None,
        });

        // 超过最大可见数：让最旧的普通卡片进入退场（保留退出动画，不瞬间消失）
        let max_cards = settings.max_stacked_toasts.clamp(1, SLOT_COUNT);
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
            begin_exit(&mut st.items[v]);
            write_slot_full(&st, v);
        }

        st.work_area = Some(screen_work_area());
        // 初始化新槽位初始态（current_y = target_y + 16、current_opacity = 0）并显示窗口，
        // 随后在窗口已显示状态下立即启动 8ms 显式动画 Timer
        relayout(&mut st, &settings);
        if let Some(rt) = st.runtime.as_ref() {
            // 先让窗口提交初始态（current_y = target_y + 16、opacity = 0）一帧，再启动 8ms 显式缓动
            rt.win.window().request_redraw();
        }
        ensure_house_timer(self, &mut st);
        ensure_anim_if_needed(self, &mut st, &settings);
    }

    pub fn finish_by_key(
        &self,
        key: &str,
        title: &str,
        body: &str,
        icon: &str,
        tone: i32,
        duration_ms: u64,
    ) {
        let mut st = self.state.borrow_mut();
        let now = Instant::now();
        if let Some(idx) = st
            .items
            .iter()
            .position(|it| !it.exiting && it.replace_key.as_deref() == Some(key))
        {
            let item = &mut st.items[idx];
            item.remaining_ms = duration_ms.max(300) as f64;
            item.dismiss_requested = false;
            item.action_requested = false;
            item.pending_content = Some(PendingContent {
                title: title.to_string(),
                body: body.to_string(),
                icon: icon.to_string(),
                tone,
                loading: false,
                show_progress: false,
            });
            item.content_visible = false;
            item.swap_due = Some(now + Duration::from_millis(SWAP_MS));
            write_slot_full(&st, idx);
            ensure_anim_timer(self, &mut st);
            ensure_house_timer(self, &mut st);
        } else {
            drop(st);
            self.show_keyed(
                title,
                body,
                icon,
                duration_ms,
                tone,
                key,
                false,
                false,
                false,
            );
        }
    }

    /// 手机撤回通知：按 replace_key 直接让对应卡片退场（不播放内容切换，不重新弹出）。
    pub fn dismiss_by_key(&self, key: &str) {
        let mut st = self.state.borrow_mut();
        let mut changed = false;
        for idx in 0..st.items.len() {
            if !st.items[idx].exiting && st.items[idx].replace_key.as_deref() == Some(key) {
                begin_exit(&mut st.items[idx]);
                write_slot_full(&st, idx);
                changed = true;
            }
        }
        if changed {
            ensure_anim_timer(self, &mut st);
            ensure_house_timer(self, &mut st);
        }
    }

    /// 原地更新加载中卡片的标题/正文（发送进度百分比用），不触发两态淡出切换。
    pub fn update_loading_by_key(&self, key: &str, title: &str, body: &str) {
        let mut st = self.state.borrow_mut();
        if let Some(idx) = st
            .items
            .iter()
            .position(|it| !it.exiting && it.replace_key.as_deref() == Some(key))
        {
            let same = st.items[idx].title == title && st.items[idx].body == body;
            if same {
                return;
            }
            st.items[idx].title = title.to_string();
            st.items[idx].body = body.to_string();
            st.items[idx].pending_content = None;
            st.items[idx].content_visible = true;
            write_slot_full(&st, idx);
        } else {
            drop(st);
            self.show_keyed(title, body, "send", 0, 0, key, true, true, true);
        }
    }
}

fn log_line(message: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("md3-notify-rust.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{message}");
    }
}

fn ensure_anim_timer(mgr: &ToastManager, st: &mut StackState) {
    if st.runtime.is_some() && !mgr.anim_running.replace(true) {
        mgr.anim_timer.stop();
        st.last_anim_tick = Some(Instant::now());
        let state = Rc::clone(&mgr.state);
        let settings = Rc::clone(&mgr.settings);
        let timer = Rc::clone(&mgr.anim_timer);
        let running = Rc::clone(&mgr.anim_running);
        let heights = Rc::clone(&mgr.heights);
        let house_timer = Rc::clone(&mgr.house_timer);
        let house_running = Rc::clone(&mgr.house_running);
        mgr.anim_timer.start(
            TimerMode::Repeated,
            Duration::from_millis(TICK_MS),
            move || {
                anim_tick(
                    &state,
                    &settings,
                    &timer,
                    &running,
                    &heights,
                    &house_timer,
                    &house_running,
                )
            },
        );
    }
}

fn ensure_house_timer(mgr: &ToastManager, st: &mut StackState) {
    if st.runtime.is_some() && !mgr.house_running.replace(true) {
        mgr.house_timer.stop();
        st.last_house_tick = Some(Instant::now());
        let state = Rc::clone(&mgr.state);
        let settings = Rc::clone(&mgr.settings);
        let house_timer = Rc::clone(&mgr.house_timer);
        let house_running = Rc::clone(&mgr.house_running);
        let heights = Rc::clone(&mgr.heights);
        let anim_timer = Rc::clone(&mgr.anim_timer);
        let anim_running = Rc::clone(&mgr.anim_running);
        mgr.house_timer.start(
            TimerMode::Repeated,
            Duration::from_millis(HOUSE_MS),
            move || {
                house_tick(
                    &state,
                    &settings,
                    &house_timer,
                    &house_running,
                    &anim_timer,
                    &anim_running,
                    &heights,
                )
            },
        );
    }
}

fn ensure_anim_if_needed(mgr: &ToastManager, st: &mut StackState, settings: &ToastSettings) {
    let has_pending = st.items.iter().any(|it| {
        it.swap_due.is_some()
            || it.exiting
            || (!settings.disable_animations
                && ((it.current_y - it.target_y).abs() >= Y_EPSILON
                    || (it.current_opacity - it.target_opacity).abs() >= OPACITY_EPSILON))
    });
    if has_pending {
        ensure_anim_timer(mgr, st);
    }
}

fn create_runtime(
    state: Rc<RefCell<StackState>>,
    heights: Rc<RefCell<Vec<(i32, f32)>>>,
    theme_snap: &ThemeSnapshot,
    settings: &ToastSettings,
) -> Result<ToastRuntime, slint::PlatformError> {
    let win = ToastStackWindow::new()?;
    crate::loading_shapes::install_toast(&win);
    win.set_card_width(settings.visual_width_px.clamp(280.0, 640.0));
    win.set_font_scale(settings.notif_font_size_px.clamp(10, 24) as f32 / 12.0);
    win.set_stack_height(0.0);
    win.set_card_radius(settings.corner_radius.max(0) as f32);
    win.set_animations_enabled(!settings.disable_animations);
    theme::apply_to_toast(&win, theme_snap);
    for slot in 0..SLOT_COUNT {
        deactivate_slot_in_win(&win, slot);
    }

    {
        let state = Rc::clone(&state);
        win.on_card_clicked(move |id| {
            if let Ok(mut st) = state.try_borrow_mut() {
                if let Some(item) = st
                    .items
                    .iter_mut()
                    .find(|i| i.id as i32 == id && !i.exiting)
                {
                    item.action_requested = true;
                    item.dismiss_requested = true;
                }
            }
        });
    }
    {
        let state = Rc::clone(&state);
        win.on_card_action(move |id, which| {
            if let Ok(mut st) = state.try_borrow_mut() {
                let Some(idx) = st
                    .items
                    .iter()
                    .position(|i| i.id as i32 == id && !i.exiting)
                else {
                    return;
                };
                st.items[idx].button_action = Some(which.max(0) as usize);
            }
        });
    }
    {
        let state = Rc::clone(&state);
        win.on_card_dismissed(move |id| {
            if let Ok(mut st) = state.try_borrow_mut() {
                if let Some(item) = st
                    .items
                    .iter_mut()
                    .find(|i| i.id as i32 == id && !i.exiting)
                {
                    item.dismiss_requested = true;
                }
            }
        });
    }
    {
        win.on_card_height_changed(move |id, h| {
            if h.is_finite() && h > 10.0 {
                heights.borrow_mut().push((id, h));
            }
        });
    }
    Ok(ToastRuntime {
        win,
        hit_test_installed: false,
    })
}

fn empty_slot_info() -> ToastSlotInfo {
    ToastSlotInfo {
        id: -1,
        active: false,
        exiting: false,
        sticky: false,
        title: SharedString::from(""),
        body: SharedString::from(""),
        icon: SharedString::from(""),
        tone: 0,
        loading: false,
        content_visible: true,
        hovered: false,
        long_body: false,
        min_height: 0.0,
        action1: SharedString::from(""),
        action2: SharedString::from(""),
        reply_available: false,
    }
}

fn slot_info_from_item(item: &ToastItem) -> ToastSlotInfo {
    ToastSlotInfo {
        id: item.id as i32,
        active: true,
        exiting: item.exiting,
        sticky: item.sticky,
        title: SharedString::from(item.title.as_str()),
        body: SharedString::from(item.body.as_str()),
        icon: SharedString::from(item.icon.as_str()),
        tone: item.tone,
        loading: item.loading,
        content_visible: item.content_visible,
        hovered: item.hovered,
        long_body: item.payload.kind == "notif",
        min_height: item.locked_height,
        action1: SharedString::from(
            item.payload
                .actions
                .get(0)
                .map(String::as_str)
                .unwrap_or(""),
        ),
        action2: SharedString::from(
            item.payload
                .actions
                .get(1)
                .map(String::as_str)
                .unwrap_or(""),
        ),
        reply_available: item.payload.request_reply_id.is_some(),
    }
}

fn set_slot_info_in_win(win: &ToastStackWindow, slot: usize, info: ToastSlotInfo) {
    match slot {
        0 => win.set_s0_info(info),
        1 => win.set_s1_info(info),
        2 => win.set_s2_info(info),
        3 => win.set_s3_info(info),
        4 => win.set_s4_info(info),
        5 => win.set_s5_info(info),
        6 => win.set_s6_info(info),
        _ => win.set_s7_info(info),
    }
}

fn set_slot_anim_in_win(win: &ToastStackWindow, slot: usize, current_y: f32, current_opacity: f32) {
    match slot {
        0 => {
            win.set_s0_current_y(current_y);
            win.set_s0_current_opacity(current_opacity);
        }
        1 => {
            win.set_s1_current_y(current_y);
            win.set_s1_current_opacity(current_opacity);
        }
        2 => {
            win.set_s2_current_y(current_y);
            win.set_s2_current_opacity(current_opacity);
        }
        3 => {
            win.set_s3_current_y(current_y);
            win.set_s3_current_opacity(current_opacity);
        }
        4 => {
            win.set_s4_current_y(current_y);
            win.set_s4_current_opacity(current_opacity);
        }
        5 => {
            win.set_s5_current_y(current_y);
            win.set_s5_current_opacity(current_opacity);
        }
        6 => {
            win.set_s6_current_y(current_y);
            win.set_s6_current_opacity(current_opacity);
        }
        _ => {
            win.set_s7_current_y(current_y);
            win.set_s7_current_opacity(current_opacity);
        }
    }
}

fn deactivate_slot_in_win(win: &ToastStackWindow, slot: usize) {
    set_slot_info_in_win(win, slot, empty_slot_info());
    set_slot_anim_in_win(win, slot, 0.0, 0.0);
}

/// 写入整张卡片（info + 动画状态）；用于状态/内容/布局变化，不用于每帧动画。
fn write_slot_full(st: &StackState, item_idx: usize) {
    let Some(rt) = st.runtime.as_ref() else {
        return;
    };
    let Some(item) = st.items.get(item_idx) else {
        return;
    };
    if item.slot >= SLOT_COUNT {
        return;
    }
    set_slot_info_in_win(&rt.win, item.slot, slot_info_from_item(item));
    set_slot_anim_in_win(&rt.win, item.slot, item.current_y, item.current_opacity);
}

/// 仅更新槽位内容信息（hover / 两态切换等），保留当前动画位置。
fn write_slot_info_only(st: &StackState, item_idx: usize) {
    let Some(rt) = st.runtime.as_ref() else {
        return;
    };
    let Some(item) = st.items.get(item_idx) else {
        return;
    };
    if item.slot < SLOT_COUNT {
        set_slot_info_in_win(&rt.win, item.slot, slot_info_from_item(item));
    }
}

fn estimate_card_height(body: &str, visual_w: f32, long_body: bool, font_px: i32) -> f32 {
    let scale = font_px.clamp(10, 24) as f32 / 12.0;
    // 与 ui/toast.slint 的自然布局高度一致：
    // 单行标题 + 单行正文 = 29 + 52*scale；每多一行正文 +23*scale。
    if body.trim().is_empty() {
        return (29.0 + 30.0 * scale).ceil().max(68.0);
    }
    let max_lines = if long_body { 12usize } else { 2usize };
    // 实际正文可用宽度 = 卡片宽 - 左右 padding(32) - 图标(36) - 间距(12) = 卡片宽 - 80。
    let text_width = (visual_w.clamp(280.0, 640.0) - 80.0).max(60.0);
    let mut lines = 1usize;
    let mut width = 0.0f32;
    for ch in body.chars() {
        if ch == '\n' {
            if lines < max_lines {
                lines += 1;
                width = 0.0;
            }
            continue;
        }
        let char_w = if ch.is_ascii() {
            6.8 * scale
        } else {
            12.2 * scale
        };
        if width + char_w > text_width && lines < max_lines {
            lines += 1;
            width = char_w;
        } else {
            width += char_w;
        }
    }
    let extra_lines = lines.saturating_sub(1) as f32;
    let extra_title_lines = if long_body { 1.0 } else { 0.0 };
    (29.0 + 52.0 * scale + extra_lines * 23.0 * scale + extra_title_lines * 20.0 * scale)
        .ceil()
        .max(68.0)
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

/// 开始退场：仅设置目标状态（target_opacity = 0, target_y -= 14），由 8ms 显式缓动驱动到
/// current_opacity <= 0.02 后再回收槽位，绝不直接隐藏造成闪灭。
fn begin_exit(item: &mut ToastItem) {
    if item.exiting {
        return;
    }
    item.exiting = true;
    item.hovered = false;
    item.remaining_ms = 0.0;
    item.target_opacity = 0.0;
    item.target_y -= EXIT_LIFT;
    item.dismiss_requested = false;
    item.action_requested = false;
}

#[derive(Debug, Clone)]
struct CardPlan {
    targets: Vec<(u64, f32)>,
    win_x: f32,
    win_y: f32,
    win_w: f32,
    win_h: f32,
    scale: f32,
}

fn compute_plan(st: &StackState, settings: &ToastSettings, work: WorkArea, scale: f32) -> CardPlan {
    let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
    let win_w = visual_w + MARGIN * 2.0;
    let gap = (settings.toast_gap_px.max(0) as f32).min(MAX_CARD_GAP);
    let max_cards = settings.max_stacked_toasts.clamp(1, SLOT_COUNT) as f32;
    // 预留退场过渡中的额外槽位（最多 8 个固定槽位），窗口高度在显示期间保持固定
    let reserve_cards = (max_cards + 2.0).min(SLOT_COUNT as f32);
    let pos = settings.card_position.to_ascii_lowercase();
    let anchor_top = pos.contains("top");
    let anchor_left = pos.contains("left");

    let wl = work.left as f32 / scale;
    let wt = work.top as f32 / scale;
    let wr = work.right as f32 / scale;
    let wb = work.bottom as f32 / scale;
    let work_h = (wb - wt).max(160.0);
    // 顶部留 MARGIN（阴影），底部留 BOTTOM_ENTER_RUNWAY（阴影 + 从下往上入场滑行跑道）
    let reserve_h = (MARGIN
        + BOTTOM_ENTER_RUNWAY
        + reserve_cards * MAX_CARD_HEIGHT_LOGICAL
        + (reserve_cards - 1.0) * gap)
        .min(work_h)
        .max(MARGIN + BOTTOM_ENTER_RUNWAY + MAX_CARD_HEIGHT_LOGICAL);
    let edge = settings.edge_offset_px.max(0) as f32;

    let x_raw = if anchor_left {
        wl + edge - MARGIN
    } else {
        wr - edge - visual_w - MARGIN
    };
    let win_x = x_raw.clamp(wl, (wr - win_w).max(wl));
    let win_y = if anchor_top {
        let raw = wt + settings.top_offset_px.max(0) as f32 - MARGIN;
        raw.max(wt).min((wb - reserve_h).max(wt))
    } else {
        let bottom = (wb - edge + MARGIN).min(wb);
        (bottom - reserve_h).max(wt)
    };

    let pin_sticky = settings.pin_sticky_toast_bottom;
    let n = st.items.len();
    let mut targets: Vec<(u64, f32)> = Vec::with_capacity(n);
    if anchor_top {
        let mut order: Vec<usize> = (0..n).collect();
        if pin_sticky {
            order.sort_by_key(|&i| {
                let it = &st.items[i];
                if it.sticky {
                    (1u8, it.seq as i64)
                } else {
                    (0u8, -(it.seq as i64))
                }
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
            order.sort_by_key(|&i| {
                let it = &st.items[i];
                if it.sticky {
                    (0u8, it.seq as i64)
                } else {
                    (1u8, -(it.seq as i64))
                }
            });
        } else {
            order.sort_by_key(|&i| std::cmp::Reverse(st.items[i].seq));
        }
        let mut cursor = reserve_h - BOTTOM_ENTER_RUNWAY;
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
        win_h: reserve_h,
        scale,
    }
}

fn apply_window_geometry(
    rt: &mut ToastRuntime,
    plan: &CardPlan,
    settings: &ToastSettings,
    mouse_transparent: bool,
) {
    let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
    rt.win.set_card_width(visual_w);
    rt.win
        .set_stack_height((plan.win_h - MARGIN * 2.0).max(0.0));
    rt.win
        .window()
        .set_size(LogicalSize::new(plan.win_w, plan.win_h));
    let px = (plan.win_x * plan.scale).round() as i32;
    let py = (plan.win_y * plan.scale).round() as i32;
    rt.win.window().set_position(PhysicalPosition::new(px, py));
    if !rt.win.window().is_visible() {
        let _ = rt.win.show();
    }
    if !rt.hit_test_installed {
        rt.hit_test_installed = theme::install_pass_through_hit_test(&rt.win);
    }
    theme::apply_toast_overlay_window(&rt.win, mouse_transparent);
}

/// 更新透明区域点击穿透的命中矩形（物理像素）：覆盖每张卡片 current_y..target_y 的滑行范围 + 阴影余量。
fn refresh_hit_regions(st: &StackState, settings: &ToastSettings) {
    if !st.win_shown {
        return;
    }
    let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
    let scale = st.win_scale.max(0.5);
    let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
    for item in &st.items {
        let low = item.current_y.min(item.target_y) - 8.0;
        let high = item.current_y.max(item.target_y) + item.height_log + 16.0;
        let left = (st.win_x + MARGIN) * scale;
        let top = (st.win_y + low) * scale;
        let right = (st.win_x + MARGIN + visual_w + 4.0) * scale;
        let bottom = (st.win_y + high) * scale;
        rects.push((
            left.floor() as i32,
            top.floor() as i32,
            right.ceil() as i32,
            bottom.ceil() as i32,
        ));
    }
    theme::set_toast_hit_regions(rects);
}

/// 统一布局：仅更新每张卡片 target_y（及新槽位初始 current_y = target_y + 16 / opacity 0），
/// 已有槽位的 current_y 绝不被重置；窗口仅在首次显示 / 设置 / 工作区变化时调整几何，动画期间固定。
fn relayout(st: &mut StackState, settings: &ToastSettings) {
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
        let mut actual_scale: Option<f32> = None;
        let transparent = !st.hovered;
        if let Some(rt) = st.runtime.as_mut() {
            apply_window_geometry(rt, &plan, settings, transparent);
            actual_scale = Some(rt.win.window().scale_factor().max(0.5));
        }
        if let Some(actual) = actual_scale {
            if (actual - scale).abs() > 0.01 {
                plan = compute_plan(st, settings, work, actual);
                if let Some(rt) = st.runtime.as_mut() {
                    apply_window_geometry(rt, &plan, settings, transparent);
                }
            }
        }
        st.win_shown = true;
    } else {
        let geometry_changed = (plan.win_h - st.win_h).abs() > 0.5
            || (plan.win_w - st.win_w).abs() > 0.5
            || (plan.win_y - st.win_y).abs() > 0.5
            || (plan.win_x - st.win_x).abs() > 0.5
            || (scale - st.win_scale).abs() > 0.01;
        if geometry_changed && let Some(rt) = st.runtime.as_mut() {
            let transparent = !st.hovered;
            apply_window_geometry(rt, &plan, settings, transparent);
        }
    }
    st.win_x = plan.win_x;
    st.win_y = plan.win_y;
    st.win_w = plan.win_w;
    st.win_h = plan.win_h;
    st.win_scale = plan.scale;

    let map: HashMap<u64, f32> = plan.targets.iter().copied().collect();
    for idx in 0..st.items.len() {
        let base = map.get(&st.items[idx].id).copied().unwrap_or(MARGIN);
        let item = &mut st.items[idx];
        let target = if item.exiting { base - EXIT_LIFT } else { base };
        if !item.initialized {
            item.target_y = target;
            item.target_opacity = if item.exiting { 0.0 } else { 1.0 };
            if settings.disable_animations {
                item.current_y = target;
                item.current_opacity = item.target_opacity;
            } else {
                item.current_y = target + ENTER_OFFSET;
                item.current_opacity = 0.0;
            }
            item.initialized = true;
        } else if (item.target_y - target).abs() > 0.05 {
            item.target_y = target;
        }
        if settings.disable_animations {
            item.current_y = item.target_y;
            item.current_opacity = item.target_opacity;
        }
    }
    for idx in 0..st.items.len() {
        write_slot_full(st, idx);
    }
    refresh_hit_regions(st, settings);
}

fn apply_pending_content_if_due(st: &mut StackState, now: Instant) -> bool {
    let mut changed = false;
    for idx in 0..st.items.len() {
        let due = st.items[idx].swap_due.map(|d| d <= now).unwrap_or(false);
        if !due {
            continue;
        }
        if let Some(p) = st.items[idx].pending_content.take() {
            let item = &mut st.items[idx];
            item.title = p.title;
            item.body = p.body;
            item.icon = p.icon;
            item.tone = p.tone;
            item.loading = p.loading;
            item.show_progress = p.show_progress;
            // 不重置 height_log：保留上一态真实高度；内容变短时由 Slint min-height 锁住原矩形，
            // 只有新内容自然高度超过已锁定高度时才由 card-height-changed 回报并向上生长。
        }
        st.items[idx].content_visible = true;
        st.items[idx].swap_due = None;
        changed = true;
    }
    changed
}

fn process_heights(st: &mut StackState, heights: &Rc<RefCell<Vec<(i32, f32)>>>) -> bool {
    let reported = std::mem::take(&mut *heights.borrow_mut());
    let mut changed = false;
    for (id, h) in reported {
        if let Some(item) = st.items.iter_mut().find(|i| i.id as i32 == id) {
            if item.replace_key.is_some() && h > item.locked_height + 0.5 {
                item.locked_height = h;
                changed = true;
            }
            if (item.height_log - h).abs() > 0.5 {
                item.height_log = h;
                changed = true;
            }
        }
    }
    changed
}

/// 显式 8ms 动画 tick：用真实 Instant dt 做指数阻尼缓动，直接写 current_y / current_opacity；
/// 全部槽位收敛（且无待切换内容）后立刻停止 8ms 动画定时器。
fn anim_tick(
    state: &Rc<RefCell<StackState>>,
    settings: &Rc<RefCell<ToastSettings>>,
    timer: &Rc<Timer>,
    running: &Rc<Cell<bool>>,
    heights: &Rc<RefCell<Vec<(i32, f32)>>>,
    house_timer: &Rc<Timer>,
    house_running: &Rc<Cell<bool>>,
) {
    let settings = settings.borrow().clone();
    let mut st = state.borrow_mut();
    if st.runtime.is_none() || st.items.is_empty() {
        timer.stop();
        running.set(false);
        st.last_anim_tick = None;
        return;
    }
    let now = Instant::now();

    // 1. 两态内容切换 + 高度回报（若发生变化则重排 target_y）
    let mut relayout_needed = apply_pending_content_if_due(&mut st, now);
    if process_heights(&mut st, heights) {
        relayout_needed = true;
    }
    if relayout_needed {
        relayout(&mut st, &settings);
    }

    // 2. 真实 dt 指数阻尼：current += (target - current) * (1 - exp(-dt * k))
    let dt = st
        .last_anim_tick
        .map(|t| now.saturating_duration_since(t).as_secs_f32())
        .unwrap_or(TICK_MS as f32 / 1000.0)
        .clamp(0.001, 0.1);
    st.last_anim_tick = Some(now);
    let animate = !settings.disable_animations;
    let factor_y = 1.0 - (-dt * Y_STIFFNESS).exp();
    let factor_opacity = 1.0 - (-dt * OPACITY_STIFFNESS).exp();

    for idx in 0..st.items.len() {
        let (slot, cy, co) = {
            let item = &mut st.items[idx];
            if animate {
                item.current_y += (item.target_y - item.current_y) * factor_y;
                item.current_opacity +=
                    (item.target_opacity - item.current_opacity) * factor_opacity;
                if (item.current_y - item.target_y).abs() < 0.05 {
                    item.current_y = item.target_y;
                }
                if (item.current_opacity - item.target_opacity).abs() < 0.002 {
                    item.current_opacity = item.target_opacity;
                }
            } else {
                item.current_y = item.target_y;
                item.current_opacity = item.target_opacity;
            }
            (item.slot, item.current_y, item.current_opacity)
        };
        if let Some(rt) = st.runtime.as_ref() {
            set_slot_anim_in_win(&rt.win, slot, cy, co);
        }
    }

    // 3. 退场回收：current_opacity <= 0.02 后释放槽位（active=false / visible=false）
    let mut retired = false;
    let mut i = 0usize;
    while i < st.items.len() {
        if st.items[i].exiting && st.items[i].current_opacity <= RETIRE_OPACITY {
            let slot = st.items[i].slot;
            st.items.remove(i);
            if let Some(rt) = st.runtime.as_ref() {
                deactivate_slot_in_win(&rt.win, slot);
            }
            retired = true;
        } else {
            i += 1;
        }
    }
    if retired && !st.items.is_empty() {
        // 剩余卡片重新计算 target_y 并继续由指数阻尼平滑补位
        relayout(&mut st, &settings);
    }
    refresh_hit_regions(&st, &settings);

    // 4. 没有任何可见槽位：隐藏窗口、清空命中区、停止全部定时器并回收工作集
    if st.items.is_empty() {
        cleanup_empty_stack(&mut st);
        timer.stop();
        running.set(false);
        st.last_anim_tick = None;
        house_timer.stop();
        house_running.set(false);
        st.last_house_tick = None;
        return;
    }

    // 5. 收敛判定：全部槽位 |y| < 0.5 且 |opacity| < 0.01 且无待切换内容后立即停止 8ms 定时器
    let pending_fast = st.items.iter().any(|it| it.swap_due.is_some());
    let still_moving = st.items.iter().any(|it| {
        (it.current_y - it.target_y).abs() >= Y_EPSILON
            || (it.current_opacity - it.target_opacity).abs() >= OPACITY_EPSILON
    });
    if !still_moving && !pending_fast {
        for idx in 0..st.items.len() {
            let item = &mut st.items[idx];
            if item.current_y != item.target_y || item.current_opacity != item.target_opacity {
                item.current_y = item.target_y;
                item.current_opacity = item.target_opacity;
                let (slot, cy, co) = (item.slot, item.current_y, item.current_opacity);
                if let Some(rt) = st.runtime.as_ref() {
                    set_slot_anim_in_win(&rt.win, slot, cy, co);
                }
            }
        }
        timer.stop();
        running.set(false);
        st.last_anim_tick = None;
    }
}

/// 低频 housekeeping（80ms，仅在存在可见卡片时运行）：处理点击/关闭请求、悬停暂停倒计时、
/// 悬停阴影/× 渐显、倒计时到期退场、工作区/DPI 变化；无卡片时立即停止。
fn house_tick(
    state: &Rc<RefCell<StackState>>,
    settings_rc: &Rc<RefCell<ToastSettings>>,
    house_timer: &Rc<Timer>,
    house_running: &Rc<Cell<bool>>,
    anim_timer: &Rc<Timer>,
    anim_running: &Rc<Cell<bool>>,
    heights: &Rc<RefCell<Vec<(i32, f32)>>>,
) {
    let settings = settings_rc.borrow().clone();
    let mut st = state.borrow_mut();
    if st.runtime.is_none() || st.items.is_empty() {
        house_timer.stop();
        house_running.set(false);
        st.last_house_tick = None;
        return;
    }
    let now = Instant::now();
    let dt_ms = st
        .last_house_tick
        .map(|t| now.saturating_duration_since(t).as_secs_f64() * 1000.0)
        .unwrap_or(HOUSE_MS as f64)
        .clamp(0.0, 500.0);
    st.last_house_tick = Some(now);

    let mut relayout_needed = process_heights(&mut st, heights);
    if apply_pending_content_if_due(&mut st, now) {
        // anim_tick 通常已处理；若动画定时器刚停这里兜底
        for idx in 0..st.items.len() {
            write_slot_full(&st, idx);
        }
        relayout_needed = true;
    }

    // 1. 点击动作 / 关闭按钮 → 开始显式退场
    let mut started_exit = false;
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
            begin_exit(&mut st.items[idx]);
            write_slot_full(&st, idx);
            started_exit = true;
        } else if let Some(which) = st.items[idx].button_action.take() {
            let mut payload = st.items[idx].payload.clone();
            payload.action_index = Some(which);
            if !payload.kind.is_empty() {
                st.actions.push(payload);
            }
            // 动作按钮点击后卡片退场；回复按钮保留卡片，等发送成功或手机撤回通知
            if which != 2 {
                begin_exit(&mut st.items[idx]);
                write_slot_full(&st, idx);
                started_exit = true;
            }
        } else if st.items[idx].dismiss_requested {
            st.items[idx].dismiss_requested = false;
            begin_exit(&mut st.items[idx]);
            write_slot_full(&st, idx);
            started_exit = true;
        }
    }

    // 2. 悬停检测：悬停时暂停倒计时，并驱动阴影/× 过渡（内部 Slint 过渡仍轻量保留）
    st.cursor = cursor_position();
    st.refresh_ticks = st.refresh_ticks.wrapping_add(1);
    let visual_w = settings.visual_width_px.clamp(280.0, 640.0);
    let hovered = match (st.cursor, st.win_scale, st.win_shown) {
        (Some((cx, cy)), scale, true) => {
            let scale = scale.max(0.5);
            let left = ((st.win_x + MARGIN) * scale).floor() as i32;
            let right = ((st.win_x + MARGIN + visual_w) * scale).ceil() as i32;
            cx >= left - 2
                && cx <= right + 2
                && st.items.iter().any(|item| {
                    let top = ((st.win_y + item.current_y - 6.0) * scale).floor() as i32;
                    let bottom = ((st.win_y + item.current_y + item.height_log + 10.0) * scale)
                        .ceil() as i32;
                    cy >= top && cy <= bottom
                })
        }
        _ => false,
    };
    if hovered != st.hovered {
        st.hovered = hovered;
        if let Some(rt) = st.runtime.as_ref() {
            // 鼠标不在卡片上：整窗开启跨进程穿透；进入卡片后关闭穿透以接收悬停/点击
            theme::apply_toast_overlay_window(&rt.win, !hovered);
        }
        for idx in 0..st.items.len() {
            st.items[idx].hovered = hovered && !st.items[idx].exiting;
            write_slot_info_only(&st, idx);
        }
    }

    // 3. 倒计时（非悬停时用真实 dt 递减；loading 卡片不自动消失）
    let mut exit_indices: Vec<usize> = Vec::new();
    if !st.hovered {
        for idx in 0..st.items.len() {
            let item = &mut st.items[idx];
            if !item.exiting && !item.loading && item.remaining_ms > 0.0 {
                item.remaining_ms -= dt_ms;
                if item.remaining_ms <= 0.0 {
                    begin_exit(item);
                    exit_indices.push(idx);
                }
            }
        }
    }
    for idx in exit_indices {
        write_slot_full(&st, idx);
        started_exit = true;
    }

    // 4. 工作区 / DPI 低频复查（约每 10 个 housekeeping tick）
    if st.refresh_ticks % 10 == 0 {
        let old = st.work_area;
        st.work_area = Some(screen_work_area());
        if old.map(|w| (w.left, w.top, w.right, w.bottom))
            != st.work_area.map(|w| (w.left, w.top, w.right, w.bottom))
        {
            relayout_needed = true;
        }
    }
    if relayout_needed {
        relayout(&mut st, &settings);
    }
    // 命中区由 relayout / anim_tick 同步更新；静态无变化时无需每 80ms 重新分配 Vec。

    let has_pending_anim = started_exit
        || relayout_needed
        || st.items.iter().any(|it| {
            it.swap_due.is_some()
                || it.exiting
                || (!settings.disable_animations
                    && ((it.current_y - it.target_y).abs() >= Y_EPSILON
                        || (it.current_opacity - it.target_opacity).abs() >= OPACITY_EPSILON))
        });
    if has_pending_anim {
        if st.runtime.is_some() && !anim_running.replace(true) {
            anim_timer.stop();
            st.last_anim_tick = Some(Instant::now());
            let state_clone = Rc::clone(state);
            let settings_clone = Rc::clone(settings_rc);
            let timer_clone = Rc::clone(anim_timer);
            let running_clone = Rc::clone(anim_running);
            let heights_clone = Rc::clone(heights);
            let house_clone = Rc::clone(house_timer);
            let house_running_clone = Rc::clone(house_running);
            anim_timer.start(
                TimerMode::Repeated,
                Duration::from_millis(TICK_MS),
                move || {
                    anim_tick(
                        &state_clone,
                        &settings_clone,
                        &timer_clone,
                        &running_clone,
                        &heights_clone,
                        &house_clone,
                        &house_running_clone,
                    )
                },
            );
        }
    }
}

fn cleanup_empty_stack(st: &mut StackState) {
    let rt = st.runtime.take();
    st.win_shown = false;
    st.work_area = None;
    st.hovered = false;
    st.win_h = 0.0;
    st.win_w = 0.0;
    st.win_x = 0.0;
    st.win_y = 0.0;
    if let Some(rt) = rt {
        let _ = rt.win.hide();
        drop(rt);
    }
    theme::set_toast_hit_regions(Vec::new());
    theme::trim_working_set();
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

#[cfg(windows)]
pub(crate) fn screen_work_area() -> WorkArea {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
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
    fn estimate_height_grows_for_two_lines() {
        let one = estimate_card_height("short", 360.0, false, 12);
        let two = estimate_card_height(
            "这是一段非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常长的正文内容",
            360.0,
            false,
            12,
        );
        let long = estimate_card_height("第一行\n第二行\n第三行\n第四行\n第五行", 360.0, true, 12);
        assert_eq!(one, 81.0);
        assert_eq!(two, 104.0);
        assert!(long > two);
        // 单行发送中/成功卡保持原有 81px 紧凑高度，不再被统一撑成两行 104px。
        assert_eq!(estimate_card_height("正在发送…", 360.0, false, 12), 81.0);
        assert_eq!(estimate_card_height("已发送成功", 360.0, false, 12), 81.0);
        assert_eq!(estimate_card_height("正在发送…", 360.0, false, 18), 107.0);
    }

    #[test]
    fn easing_factors_progress_monotonically_and_respect_real_dt() {
        let dt = 0.016f32;
        let fy = 1.0 - (-dt * Y_STIFFNESS).exp();
        let fo = 1.0 - (-dt * OPACITY_STIFFNESS).exp();
        assert!(fy > 0.15 && fy < 0.25);
        assert!(fo > 0.2 && fo < 0.3);
        // 320ms 后 y 残余应小于 3%
        let mut y = 100.0f32;
        for _ in 0..20 {
            y += (0.0 - y) * fy;
        }
        assert!(y < 3.0, "residual y={y}");
    }
}

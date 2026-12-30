#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard_watch;
mod config;
mod folder_watch;
mod history;
mod kde;
mod loading_shapes;
mod m3shapes_data;
mod msg_window;
mod notif_watch;
mod runtime_env;
mod scrcpy;
mod send_to_phone;
mod settings;
mod settings_spring;
mod shutdown;
mod spring;
mod sunshine;
mod syncthing;
mod syncthing_api;
mod system_font;
mod theme;
mod theme_presets;
mod toast;
mod tray;
mod update_check;

use clipboard_watch::ClipboardWatchHandle;
use config::AppConfig;
use editor_ui::EditorWindow;
use folder_watch::FolderWatchHandle;
use history::HistoryStore;
use history_ui::{HistoryEntry, HistoryWindow};
use kde::{KdeEvent, KdeService, ProbeOptions};
use notif_watch::{NotifAccessState, NotifMsg, NotifWatchHandle};
use scrcpy::{AdbDevice, HotkeyHandle, ScrcpyController, ToggleOutcome};
use send_to_phone::KdeDevice;
use settings_ui::{
    KdeBuiltinDeviceItem, KdePendingPairItem, SettingsWindow, SyncthingDeviceItem,
    SyncthingFolderItem, SyncthingPendingDeviceItem, SyncthingPendingFolderItem,
    SyncthingShareItem,
};
use shutdown::ShutdownManager;
use slint::{
    CloseRequestResponse, ComponentHandle, ModelRc, PhysicalPosition, SharedString, Timer,
    TimerMode, VecModel,
};
use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use sunshine::ServiceAction;
use syncthing::SyncthingManager;
use toast::{ToastManager, ToastOptions, ToastPayload};
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

mod toast_ui {
    include!(concat!(env!("OUT_DIR"), "/toast_ui.rs"));
}

mod history_ui {
    include!(concat!(env!("OUT_DIR"), "/history_ui.rs"));
}

mod settings_ui {
    include!(concat!(env!("OUT_DIR"), "/settings_ui.rs"));
}

mod shutdown_pill_ui {
    include!(concat!(env!("OUT_DIR"), "/shutdown_pill_ui.rs"));
}

mod editor_ui {
    include!(concat!(env!("OUT_DIR"), "/editor_ui.rs"));
}

mod reply_ui {
    include!(concat!(env!("OUT_DIR"), "/reply_ui.rs"));
}

use reply_ui::ReplyWindow;

#[derive(Default, Clone)]
struct PendingReply {
    device_id: String,
    request_reply_id: String,
    context_title: String,
    context_body: String,
}

fn app_base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 把多行文本压成单行预览并按字符数截断（完整正文仍保存在历史的 `Full` 字段里）
fn preview_text(text: &str, max_chars: usize) -> String {
    let mut collapsed = String::new();
    let mut prev_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !prev_space && !collapsed.is_empty() {
                collapsed.push(' ');
                prev_space = true;
            }
        } else {
            collapsed.push(ch);
            prev_space = false;
        }
    }
    let trimmed = collapsed.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars).collect();
        out.push_str("...");
        out
    }
}

fn kind_display(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "clip" => ("剪贴板", "clipboard"),
        "notif" => ("通知", "bell"),
        "folder" => ("文件", "folder"),
        "link" => ("链接", "bell"),
        _ => ("通知", "bell"),
    }
}

/// 历史窗口的搜索与筛选映射（indices[i] = 过滤后第 i 条对应的 HistoryStore 原始下标）
#[derive(Default)]
struct HistoryViewState {
    search: String,
    indices: Vec<usize>,
}

fn history_entry_matches(item: &history::HistoryItem, search_lower: &str) -> bool {
    if search_lower.is_empty() {
        return true;
    }
    let haystacks = [
        item.kind.as_str(),
        item.title.as_str(),
        item.body.as_str(),
        item.full.as_str(),
        item.source.as_str(),
        item.time.as_str(),
        item.target_path.as_deref().unwrap_or(""),
    ];
    haystacks
        .iter()
        .any(|text| text.to_lowercase().contains(search_lower))
}

fn history_entries(
    history: &HistoryStore,
    search: &str,
    indices: &mut Vec<usize>,
) -> Vec<HistoryEntry> {
    let search_lower = search.trim().to_lowercase();
    indices.clear();
    history
        .items()
        .iter()
        .enumerate()
        .filter_map(|(orig_idx, item)| {
            if !history_entry_matches(item, &search_lower) {
                return None;
            }
            indices.push(orig_idx);
            let (kind_label, icon) = kind_display(&item.kind);
            let mut meta = String::new();
            meta.push_str(kind_label);
            if !item.time.trim().is_empty() {
                meta.push_str(" · ");
                meta.push_str(item.time.trim());
            }
            if !item.source.trim().is_empty() {
                meta.push_str(" · ");
                meta.push_str(item.source.trim());
            }
            let summary_src = if item.body.trim().is_empty() {
                &item.full
            } else {
                &item.body
            };
            let summary = preview_text(summary_src, 140);
            let title = if item.title.trim().is_empty() {
                if item.kind == "folder" {
                    "文件记录".to_string()
                } else {
                    kind_label.to_string()
                }
            } else {
                item.title.clone()
            };
            let slots = if summary.is_empty() { 2 } else { 3 };
            Some(HistoryEntry {
                kind: kind_label.into(),
                meta: meta.into(),
                title: title.into(),
                summary: summary.into(),
                icon: icon.into(),
                slots,
            })
        })
        .collect()
}

fn refresh_history_window(
    window: &HistoryWindow,
    history: &HistoryStore,
    view: &mut HistoryViewState,
) {
    let entries = history_entries(history, &view.search, &mut view.indices);
    window.set_items(ModelRc::new(VecModel::from(entries)));
}

fn refresh_open_history(
    slot: &Rc<RefCell<Option<HistoryWindow>>>,
    history: &Rc<RefCell<HistoryStore>>,
    view: &Rc<RefCell<HistoryViewState>>,
) {
    if let Some(window) = slot.borrow().as_ref() {
        let history = history.borrow();
        let mut view = view.borrow_mut();
        refresh_history_window(window, &history, &mut view);
    }
}

fn reveal_in_explorer(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let cleaned = path.replace('"', "");
        let p = Path::new(&cleaned);
        // 文件仍在：/select 定位；文件已移动：打开所在目录；路径本身是目录：直接打开
        let arg = if p.is_file() {
            format!("/select,\"{cleaned}\"")
        } else if let Some(parent) = p.parent().filter(|d| d.is_dir()) {
            format!("\"{}\"", parent.display())
        } else if p.is_dir() {
            format!("\"{}\"", p.display())
        } else {
            format!("/select,\"{cleaned}\"")
        };
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(arg)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

/// 解析筛选后的条目下标，返回原始 HistoryStore 下标
fn resolve_history_index(
    view: &Rc<RefCell<HistoryViewState>>,
    history: &Rc<RefCell<HistoryStore>>,
    filtered_index: i32,
) -> Option<(usize, String, String, String)> {
    if filtered_index < 0 {
        return None;
    }
    let orig_idx = *view.borrow().indices.get(filtered_index as usize)?;
    let store = history.borrow();
    let item = store.items().get(orig_idx)?;
    let full = if item.full.trim().is_empty() {
        item.body.clone()
    } else {
        item.full.clone()
    };
    Some((
        orig_idx,
        item.kind.clone(),
        full,
        item.target_path.clone().unwrap_or_default(),
    ))
}

fn copy_history_text(
    full_text: &str,
    copied_title: &str,
    self_copied: &Rc<RefCell<Option<String>>>,
    toasts: &Rc<ToastManager>,
) {
    if full_text.trim().is_empty() {
        toasts.show("没有可复制的内容", "该条记录正文为空", "剪贴板", 1800);
        return;
    }
    *self_copied.borrow_mut() = Some(full_text.to_string());
    match clipboard_watch::set_clipboard_text(full_text) {
        Ok(()) => toasts.show(copied_title, &preview_text(full_text, 80), "剪贴板", 1400),
        Err(err) => {
            *self_copied.borrow_mut() = None;
            toasts.show("复制失败", &err, "剪贴板", 2200);
        }
    }
}

/// 恢复上次历史窗口位置/大小，并钳制在当前显示器工作区内防越界
fn apply_saved_history_geometry(window: &HistoryWindow, cfg: &AppConfig) {
    let (Some(x), Some(y), Some(w), Some(h)) = (
        cfg.history_window_x,
        cfg.history_window_y,
        cfg.history_window_w,
        cfg.history_window_h,
    ) else {
        return;
    };
    let work = toast::screen_work_area();
    let scale = window.window().scale_factor().max(0.5);
    let max_w = (work.right - work.left).max(1);
    let max_h = (work.bottom - work.top).max(1);
    let min_w = ((360.0 * scale).round() as i32).clamp(1, max_w);
    let min_h = ((320.0 * scale).round() as i32).clamp(1, max_h);
    let w = w.clamp(min_w.min(max_w), max_w);
    let h = h.clamp(min_h.min(max_h), max_h);
    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);
    let x = x.clamp(work.left, max_x);
    let y = y.clamp(work.top, max_y);
    window
        .window()
        .set_size(slint::PhysicalSize::new(w as u32, h as u32));
    window.window().set_position(PhysicalPosition::new(x, y));
}

/// 按需创建 / 复用历史窗口；关闭时只打标记，由 poll_timer 释放窗口引用（保持低内存、无启动预热）
fn open_history_window(
    slot: &Rc<RefCell<Option<HistoryWindow>>>,
    history: &Rc<RefCell<HistoryStore>>,
    view: &Rc<RefCell<HistoryViewState>>,
    self_copied: &Rc<RefCell<Option<String>>>,
    close_flag: &Rc<Cell<bool>>,
    toasts: &Rc<ToastManager>,
    cfg: &Rc<RefCell<AppConfig>>,
    editor_request: &Rc<RefCell<Option<String>>>,
) {
    let mut guard = slot.borrow_mut();
    close_flag.set(false);
    if let Some(window) = guard.as_ref() {
        let history = history.borrow();
        let mut view = view.borrow_mut();
        refresh_history_window(window, &history, &mut view);
        drop(view);
        drop(history);
        let _ = window.show();
        theme::apply_dwm_round_corners(window);
        theme::bring_window_to_front(window);
        theme::apply_default_window_icon(window);
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_millis(120), move || {
            if let Some(win) = weak.upgrade() {
                theme::bring_window_to_front(&win);
                theme::apply_default_window_icon(&win);
            }
        });
        return;
    }

    let window = match HistoryWindow::new() {
        Ok(window) => window,
        Err(err) => {
            drop(guard);
            toasts.show("历史窗口", &format!("创建失败：{err}"), "历史", 2600);
            return;
        }
    };
    theme::apply_to_history(&window, &theme::snapshot());
    {
        let mut v = view.borrow_mut();
        window.set_search_text(v.search.clone().into());
        let history_borrow = history.borrow();
        refresh_history_window(&window, &history_borrow, &mut v);
    }

    // 搜索框：按类型/来源/时间/标题/正文/路径实时筛选（上限默认50条，无额外索引开销）
    {
        let history_ref = Rc::clone(history);
        let view_ref = Rc::clone(view);
        let weak = window.as_weak();
        window.on_search_changed(move |text| {
            view_ref.borrow_mut().search = text.to_string();
            if let Some(win) = weak.upgrade() {
                let history_borrow = history_ref.borrow();
                let mut v = view_ref.borrow_mut();
                refresh_history_window(&win, &history_borrow, &mut v);
            }
        });
    }

    // 条目主体点击：剪贴板条目打开编辑弹窗；通知条目复制完整正文；文件条目用 explorer.exe /select 定位
    {
        let history_ref = Rc::clone(history);
        let view_ref = Rc::clone(view);
        let self_copied = Rc::clone(self_copied);
        let toasts = Rc::clone(toasts);
        let editor_request = Rc::clone(editor_request);
        let cfg_ref = Rc::clone(cfg);
        window.on_item_clicked(move |index| {
            let Some((_orig, kind, full_text, target_path)) =
                resolve_history_index(&view_ref, &history_ref, index)
            else {
                return;
            };
            if kind == "link" {
                let url = if target_path.trim().is_empty() {
                    full_text.as_str()
                } else {
                    target_path.as_str()
                };
                if url.trim().is_empty() || !open_path_with_default(url.trim()) {
                    toasts.show_toned(
                        "打开链接失败",
                        "无法调用系统默认浏览器打开该链接",
                        "error",
                        2800,
                        2,
                    );
                }
                return;
            }
            if kind == "folder" {
                if target_path.trim().is_empty() {
                    toasts.show("文件定位失败", "该条记录缺少目标路径", "文件", 2000);
                } else {
                    reveal_in_explorer(&target_path);
                }
                return;
            }
            if kind == "clip" {
                let action = cfg_ref.borrow().clip_click_action.clone();
                if action.eq_ignore_ascii_case("copy") {
                    copy_history_text(&full_text, "已复制到剪贴板", &self_copied, &toasts);
                } else if action.eq_ignore_ascii_case("txt") {
                    open_clipboard_as_txt(&full_text, &toasts);
                } else {
                    *editor_request.borrow_mut() = Some(full_text);
                }
                return;
            }
            copy_history_text(&full_text, "已复制到剪贴板", &self_copied, &toasts);
        });
    }

    // 右侧 32x32 Copy IconButton：剪贴板/通知复制完整正文，文件条目复制完整路径
    {
        let history_ref = Rc::clone(history);
        let view_ref = Rc::clone(view);
        let self_copied = Rc::clone(self_copied);
        let toasts = Rc::clone(toasts);
        window.on_copy_clicked(move |index| {
            let Some((_orig, kind, full_text, target_path)) =
                resolve_history_index(&view_ref, &history_ref, index)
            else {
                return;
            };
            if kind == "folder" {
                copy_history_text(&target_path, "已复制文件路径", &self_copied, &toasts);
            } else {
                copy_history_text(&full_text, "已复制到剪贴板", &self_copied, &toasts);
            }
        });
    }

    // 原生标题栏关闭按钮：拦截关闭并交由 poll_timer 销毁窗口
    {
        let close_flag = Rc::clone(close_flag);
        let weak = window.as_weak();
        window.window().on_close_requested(move || {
            close_flag.set(true);
            if let Some(win) = weak.upgrade() {
                let _ = win.hide();
            }
            CloseRequestResponse::HideWindow
        });
    }

    let _ = window.show();
    {
        let cfg_now = cfg.borrow();
        apply_saved_history_geometry(&window, &cfg_now);
    }
    theme::apply_dwm_round_corners(&window);
    theme::bring_window_to_front(&window);
    theme::apply_default_window_icon(&window);
    {
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_millis(120), move || {
            if let Some(win) = weak.upgrade() {
                theme::bring_window_to_front(&win);
                theme::apply_default_window_icon(&win);
            }
        });
    }
    *guard = Some(window);
}

// ───────────────────────── 设置窗口 KDE 设备懒加载 ─────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum SettingsAction {
    #[default]
    None,
    Apply,
    Save,
    Cancel,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum EditorAction {
    #[default]
    None,
    Cancel,
    SaveAndCopy,
    SaveTxt,
}

#[derive(Default)]
struct KdeDeviceState {
    devices: Vec<KdeDevice>,
    loading: bool,
    loaded: bool,
    generation: u64,
    rx: Option<Receiver<(u64, Result<Vec<KdeDevice>, String>)>>,
}

#[derive(Default)]
struct SettingsAuxState {
    adb_generation: u64,
    adb_loading: bool,
    adb_rx: Option<Receiver<(u64, Result<Vec<AdbDevice>, String>)>>,
    adb_devices: Vec<AdbDevice>,
    update_checking: bool,
    update_rx: Option<Receiver<Result<update_check::CheckOutcome, String>>>,
}

fn reset_kde_state(state: &Rc<RefCell<KdeDeviceState>>) {
    let mut st = state.borrow_mut();
    st.generation = st.generation.wrapping_add(1);
    st.devices.clear();
    st.loading = false;
    st.loaded = false;
    st.rx = None;
}

/// 异步懒加载 KDE Connect 设备列表（只在切到 KDE Connect 标签页或点击刷新时触发）
fn start_kde_load(
    state: &Rc<RefCell<KdeDeviceState>>,
    weak: &slint::Weak<SettingsWindow>,
    force: bool,
    cli_path: String,
) {
    {
        let mut st = state.borrow_mut();
        if st.loading || (!force && st.loaded) {
            return;
        }
        st.generation = st.generation.wrapping_add(1);
        st.loading = true;
        st.loaded = false;
        st.rx = None;
        let generation = st.generation;
        let (tx, rx) = mpsc::channel::<(u64, Result<Vec<KdeDevice>, String>)>();
        st.rx = Some(rx);
        drop(st);
        if let Some(win) = weak.upgrade() {
            win.set_kde_loading(true);
            win.set_kde_status(SharedString::from("正在加载 KDE Connect 设备…"));
            win.set_kde_status_short(SharedString::from("加载中"));
            win.set_kde_device_labels(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            win.set_kde_device_index(-1);
        }
        let spawn_result = std::thread::Builder::new()
            .name("kde-devices".to_string())
            .spawn(move || {
                let result = send_to_phone::list_kde_devices_with(&cli_path);
                let _ = tx.send((generation, result));
            });
        if spawn_result.is_err() {
            if let Some(win) = weak.upgrade() {
                win.set_kde_loading(false);
                win.set_kde_status(SharedString::from("无法启动设备加载线程"));
                win.set_kde_status_short(SharedString::from("加载失败"));
            }
            let mut st = state.borrow_mut();
            st.loading = false;
            st.rx = None;
            return;
        }
    }
}

fn poll_kde_load(state: &Rc<RefCell<KdeDeviceState>>, window: Option<&SettingsWindow>) {
    let Some(window) = window else {
        return;
    };
    let incoming = {
        let st = state.borrow();
        st.rx.as_ref().and_then(|rx| rx.try_recv().ok())
    };
    let Some((generation, result)) = incoming else {
        return;
    };
    let mut st = state.borrow_mut();
    if generation != st.generation {
        return;
    }
    st.rx = None;
    st.loading = false;
    st.loaded = true;
    match result {
        Ok(devices) => {
            st.devices = devices;
            let labels: Vec<SharedString> = st
                .devices
                .iter()
                .map(|dev| {
                    let label = if dev.online {
                        dev.name.clone()
                    } else {
                        format!("{}（离线）", dev.name)
                    };
                    SharedString::from(label)
                })
                .collect();
            let current_id = window.get_device_id().to_string();
            let selected = st
                .devices
                .iter()
                .position(|dev| dev.id.eq_ignore_ascii_case(current_id.trim()))
                .map(|idx| idx as i32)
                .unwrap_or(-1);
            let count = st.devices.len();
            let online_count = st.devices.iter().filter(|d| d.online).count();
            drop(st);
            window.set_kde_device_labels(ModelRc::new(VecModel::from(labels)));
            window.set_kde_device_index(selected);
            window.set_kde_loading(false);
            window.set_kde_status(SharedString::from(if count == 0 {
                "未发现已配对设备，可手动填写 DeviceId 或点击「刷新设备」".to_string()
            } else if online_count == 0 {
                format!("已加载{count}台已配对设备，当前均离线")
            } else {
                format!("已加载{count}台设备，{online_count}台在线")
            }));
            window.set_kde_status_short(SharedString::from(if count == 0 {
                "未发现设备".to_string()
            } else {
                format!("{online_count}/{count} 在线")
            }));
        }
        Err(err) => {
            drop(st);
            window.set_kde_device_labels(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            window.set_kde_device_index(-1);
            window.set_kde_loading(false);
            window.set_kde_status(SharedString::from(err));
            window.set_kde_status_short(SharedString::from("加载失败"));
        }
    }
}

// ───────────────────────── 设置窗口 Syncthing 独立页（后台 REST 异步） ─────────────────────────

#[derive(Debug, Clone)]
struct SyncthingShareChoice {
    device_id: String,
    name: String,
    selected: bool,
}

enum SyncthingEvent {
    Snapshot {
        seq: u64,
        snapshot: syncthing_api::SyncthingSnapshot,
    },
    ActionDone {
        seq: u64,
        result: Result<String, String>,
        close_folder_form: bool,
    },
    ServiceDone {
        seq: u64,
        restart: bool,
        result: Result<String, String>,
    },
}

impl SyncthingEvent {
    fn seq(&self) -> u64 {
        match self {
            SyncthingEvent::Snapshot { seq, .. }
            | SyncthingEvent::ActionDone { seq, .. }
            | SyncthingEvent::ServiceDone { seq, .. } => *seq,
        }
    }
}

#[derive(Default)]
struct SyncthingPageState {
    seq: u64,
    rx: Option<Receiver<SyncthingEvent>>,
    action_busy: bool,
    active_tab: bool,
    next_refresh: Option<Instant>,
    snapshot: Option<syncthing_api::SyncthingSnapshot>,
    pending_paths: std::collections::BTreeMap<String, String>,
    share_choices: Vec<SyncthingShareChoice>,
    folder_auto_id: bool,
    close_form_on_success: bool,
    last_manager_running: bool,
}

fn generate_folder_id(label: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in label.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if ch.is_whitespace() || ch == '-' || ch == '.' {
            if !out.is_empty() && !last_dash {
                out.push('-');
                last_dash = true;
            }
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if !trimmed.is_empty() {
        return trimmed;
    }
    // 非 ASCII 名称（如中文）：生成稳定的 folder-<hash> 合法 ID
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    label.trim().hash(&mut hasher);
    format!("folder-{:08x}", hasher.finish() as u32)
}

fn reset_syncthing_page_state(state: &Rc<RefCell<SyncthingPageState>>) {
    let mut st = state.borrow_mut();
    let next_seq = st.seq.wrapping_add(1);
    *st = SyncthingPageState {
        seq: next_seq,
        ..Default::default()
    };
}

fn syncthing_input_from_window(
    win: &SettingsWindow,
    base_dir: &Path,
) -> syncthing_api::SyncthingEndpointInput {
    syncthing_api::SyncthingEndpointInput {
        base_dir: base_dir.to_path_buf(),
        home_dir: win.get_syncthing_home_dir().to_string(),
        web_url: win.get_syncthing_web_url().to_string(),
        api_key_override: win.get_syncthing_api_key().to_string(),
    }
}

fn sync_syncthing_manager_from_window(mgr: &mut SyncthingManager, win: &SettingsWindow) {
    mgr.set_options(
        win.get_syncthing_exe_path().to_string(),
        win.get_syncthing_home_dir().to_string(),
        win.get_syncthing_web_url().to_string(),
        win.get_syncthing_api_key().to_string(),
    );
}

fn build_share_choices(
    snapshot: Option<&syncthing_api::SyncthingSnapshot>,
    selected_ids: Option<&[String]>,
) -> Vec<SyncthingShareChoice> {
    let Some(snap) = snapshot else {
        return Vec::new();
    };
    snap.devices
        .iter()
        .filter(|d| !d.is_self)
        .map(|d| {
            let selected = selected_ids
                .map(|ids| ids.iter().any(|id| id.eq_ignore_ascii_case(&d.device_id)))
                .unwrap_or(false);
            SyncthingShareChoice {
                device_id: d.device_id.clone(),
                name: if d.name.trim().is_empty() {
                    d.device_id.clone()
                } else {
                    d.name.clone()
                },
                selected,
            }
        })
        .collect()
}

fn push_share_devices_model(win: &SettingsWindow, state: &SyncthingPageState) {
    let items: Vec<SyncthingShareItem> = state
        .share_choices
        .iter()
        .map(|c| SyncthingShareItem {
            device_id: SharedString::from(c.device_id.as_str()),
            name: SharedString::from(c.name.as_str()),
            selected: c.selected,
        })
        .collect();
    win.set_syncthing_share_devices(ModelRc::new(VecModel::from(items)));
}

fn push_syncthing_snapshot(
    win: &SettingsWindow,
    state: &SyncthingPageState,
    manager_running: bool,
    refresh_models: bool,
) {
    win.set_syncthing_busy(state.action_busy);
    let Some(snap) = state.snapshot.as_ref() else {
        win.set_syncthing_service_status(SharedString::from("检测中…"));
        win.set_syncthing_service_tone(0);
        win.set_syncthing_status_message(SharedString::from("正在读取 Syncthing 状态…"));
        win.set_syncthing_device_id(SharedString::from(""));
        win.set_syncthing_folders(ModelRc::new(VecModel::from(
            Vec::<SyncthingFolderItem>::new(),
        )));
        win.set_syncthing_devices(ModelRc::new(VecModel::from(
            Vec::<SyncthingDeviceItem>::new(),
        )));
        win.set_syncthing_pending_devices(ModelRc::new(VecModel::from(Vec::<
            SyncthingPendingDeviceItem,
        >::new())));
        win.set_syncthing_pending_folders(ModelRc::new(VecModel::from(Vec::<
            SyncthingPendingFolderItem,
        >::new())));
        return;
    };
    let (status, tone) = match snap.conn_state {
        syncthing_api::ServiceConnState::Running => (snap.status_text.clone(), 1),
        syncthing_api::ServiceConnState::NotRunning => {
            if manager_running {
                ("启动中…".to_string(), 0)
            } else {
                ("未启动".to_string(), 2)
            }
        }
        syncthing_api::ServiceConnState::ConnectionFailed => ("连接失败".to_string(), 3),
        syncthing_api::ServiceConnState::Unknown => ("未检测".to_string(), 0),
    };
    win.set_syncthing_service_status(SharedString::from(status.as_str()));
    win.set_syncthing_service_tone(tone);
    let message =
        if snap.conn_state == syncthing_api::ServiceConnState::Running && snap.message.is_empty() {
            let cfg_hint = if snap.config_xml.is_empty() {
                "未找到 config.xml（使用手动 API Key / Web 地址）".to_string()
            } else {
                format!("配置文件：{}", snap.config_xml)
            };
            format!("已连接 {}（{cfg_hint}）", snap.web_url)
        } else {
            snap.message.clone()
        };
    win.set_syncthing_status_message(SharedString::from(message.as_str()));
    win.set_syncthing_device_id(SharedString::from(snap.device_id.as_str()));
    if !refresh_models {
        return;
    }

    let folders: Vec<SyncthingFolderItem> = snap
        .folders
        .iter()
        .map(|f| SyncthingFolderItem {
            id: SharedString::from(f.id.as_str()),
            label: SharedString::from(f.label.as_str()),
            path: SharedString::from(f.path.as_str()),
            type_label: SharedString::from(f.type_label.as_str()),
            type_code: f.type_code,
            state_label: SharedString::from(f.state_label.as_str()),
            state_tone: f.state_tone,
            paused: f.paused,
            devices_label: SharedString::from(f.devices_label.as_str()),
            preset_ok: f.preset_ok,
            error_detail: SharedString::from(f.error_detail.as_str()),
            can_recover_marker: f.can_recover_marker,
        })
        .collect();
    win.set_syncthing_folders(ModelRc::new(VecModel::from(folders)));

    let devices: Vec<SyncthingDeviceItem> = snap
        .devices
        .iter()
        .map(|d| SyncthingDeviceItem {
            device_id: SharedString::from(d.device_id.as_str()),
            name: SharedString::from(d.name.as_str()),
            status_label: SharedString::from(d.status_label.as_str()),
            online: d.online,
            is_self: d.is_self,
            status_tone: d.status_tone,
        })
        .collect();
    win.set_syncthing_devices(ModelRc::new(VecModel::from(devices)));

    let pending_devices: Vec<SyncthingPendingDeviceItem> = snap
        .pending_devices
        .iter()
        .map(|p| SyncthingPendingDeviceItem {
            device_id: SharedString::from(p.device_id.as_str()),
            name: SharedString::from(p.name.as_str()),
            address: SharedString::from(p.address.as_str()),
            time: SharedString::from(p.time.as_str()),
        })
        .collect();
    win.set_syncthing_pending_devices(ModelRc::new(VecModel::from(pending_devices)));

    let pending_folders: Vec<SyncthingPendingFolderItem> = snap
        .pending_folders
        .iter()
        .map(|p| {
            let key = p.key();
            let local_path = state
                .pending_paths
                .get(&key)
                .cloned()
                .unwrap_or_else(|| p.default_path.clone());
            SyncthingPendingFolderItem {
                device_id: SharedString::from(p.device_id.as_str()),
                folder_id: SharedString::from(p.folder_id.as_str()),
                label: SharedString::from(p.label.as_str()),
                offered_by: SharedString::from(p.offered_by.as_str()),
                offered_name: SharedString::from(p.offered_name.as_str()),
                local_path: SharedString::from(local_path.as_str()),
            }
        })
        .collect();
    win.set_syncthing_pending_folders(ModelRc::new(VecModel::from(pending_folders)));
}

fn start_syncthing_snapshot(
    state: &Rc<RefCell<SyncthingPageState>>,
    input: syncthing_api::SyncthingEndpointInput,
) -> bool {
    let (seq, rx) = {
        let mut st = state.borrow_mut();
        if st.action_busy || st.rx.is_some() {
            return false;
        }
        st.seq = st.seq.wrapping_add(1);
        let seq = st.seq;
        let (tx, rx) = mpsc::channel::<SyncthingEvent>();
        st.rx = Some(rx);
        // 超时保护：若线程异常未回包，下次轮询重新触发
        st.next_refresh = Some(Instant::now() + Duration::from_secs(20));
        (seq, tx)
    };
    let spawn_result = std::thread::Builder::new()
        .name("syncthing-snapshot".to_string())
        .spawn(move || {
            let snapshot = syncthing_api::fetch_snapshot(&input);
            let _ = rx.send(SyncthingEvent::Snapshot { seq, snapshot });
        });
    if spawn_result.is_err() {
        let mut st = state.borrow_mut();
        st.rx = None;
        st.next_refresh = Some(Instant::now() + Duration::from_secs(2));
        return false;
    }
    true
}

fn start_syncthing_action(
    state: &Rc<RefCell<SyncthingPageState>>,
    input: syncthing_api::SyncthingEndpointInput,
    cmd: syncthing_api::SyncthingCommand,
    close_folder_form: bool,
) -> bool {
    let (seq, tx) = {
        let mut st = state.borrow_mut();
        if st.action_busy {
            return false;
        }
        st.seq = st.seq.wrapping_add(1);
        let seq = st.seq;
        let (tx, rx) = mpsc::channel::<SyncthingEvent>();
        st.rx = Some(rx);
        st.action_busy = true;
        st.close_form_on_success = close_folder_form;
        (seq, tx)
    };
    let spawn_result = std::thread::Builder::new()
        .name("syncthing-action".to_string())
        .spawn(move || {
            let result = syncthing_api::execute_command(&input, &cmd);
            let _ = tx.send(SyncthingEvent::ActionDone {
                seq,
                result,
                close_folder_form,
            });
        });
    if spawn_result.is_err() {
        let mut st = state.borrow_mut();
        st.rx = None;
        st.action_busy = false;
        return false;
    }
    true
}

fn start_syncthing_service_shutdown(
    state: &Rc<RefCell<SyncthingPageState>>,
    input: syncthing_api::SyncthingEndpointInput,
    restart: bool,
) -> bool {
    let (seq, tx) = {
        let mut st = state.borrow_mut();
        if st.action_busy {
            return false;
        }
        st.seq = st.seq.wrapping_add(1);
        let seq = st.seq;
        let (tx, rx) = mpsc::channel::<SyncthingEvent>();
        st.rx = Some(rx);
        st.action_busy = true;
        (seq, tx)
    };
    let spawn_result = std::thread::Builder::new()
        .name("syncthing-service".to_string())
        .spawn(move || {
            let result = syncthing_api::request_shutdown(&input);
            let _ = tx.send(SyncthingEvent::ServiceDone {
                seq,
                restart,
                result,
            });
        });
    if spawn_result.is_err() {
        let mut st = state.borrow_mut();
        st.rx = None;
        st.action_busy = false;
        return false;
    }
    true
}

fn poll_syncthing_ui(
    state: &Rc<RefCell<SyncthingPageState>>,
    window: Option<&SettingsWindow>,
    manager: &Rc<RefCell<SyncthingManager>>,
    toasts: &Rc<ToastManager>,
    base_dir: &Path,
) {
    let Some(win) = window else {
        return;
    };
    loop {
        let incoming = {
            let st = state.borrow();
            st.rx.as_ref().and_then(|rx| rx.try_recv().ok())
        };
        let Some(ev) = incoming else {
            break;
        };
        if ev.seq() != state.borrow().seq {
            continue;
        }
        match ev {
            SyncthingEvent::Snapshot { snapshot, .. } => {
                let running = manager.borrow_mut().is_running();
                let changed = {
                    let mut st = state.borrow_mut();
                    st.rx = None;
                    st.next_refresh = Some(Instant::now() + Duration::from_secs(2));
                    let changed = st.snapshot.as_ref() != Some(&snapshot)
                        || st.last_manager_running != running;
                    st.last_manager_running = running;
                    let mut new_paths = std::collections::BTreeMap::new();
                    for pf in &snapshot.pending_folders {
                        let key = pf.key();
                        let value = st
                            .pending_paths
                            .remove(&key)
                            .unwrap_or_else(|| pf.default_path.clone());
                        new_paths.insert(key, value);
                    }
                    st.pending_paths = new_paths;
                    st.snapshot = Some(snapshot);
                    changed
                };
                {
                    let st = state.borrow();
                    push_syncthing_snapshot(win, &st, running, changed);
                }
            }
            SyncthingEvent::ActionDone {
                result,
                close_folder_form,
                ..
            } => {
                let should_close_form = {
                    let mut st = state.borrow_mut();
                    st.rx = None;
                    st.action_busy = false;
                    if result.is_ok() {
                        st.next_refresh = Some(Instant::now());
                        close_folder_form && st.close_form_on_success
                    } else {
                        st.next_refresh = Some(Instant::now() + Duration::from_secs(2));
                        false
                    }
                };
                win.set_syncthing_busy(false);
                match result {
                    Ok(msg) => {
                        if should_close_form {
                            win.set_syncthing_folder_form_open(false);
                        }
                        toasts.show_toned("Syncthing 操作完成", &msg, "check", 2400, 1);
                        win.set_syncthing_status_message(SharedString::from(msg.as_str()));
                    }
                    Err(err) => {
                        toasts.show_toned("Syncthing 操作失败", &err, "error", 4800, 2);
                        win.set_syncthing_status_message(SharedString::from(err.as_str()));
                    }
                }
            }
            SyncthingEvent::ServiceDone {
                restart, result, ..
            } => {
                {
                    let mut st = state.borrow_mut();
                    st.rx = None;
                }
                manager.borrow_mut().reap_or_kill_owned();
                let mut final_result: Result<String, String> = match &result {
                    Ok(msg) => Ok(msg.clone()),
                    Err(err) => Err(err.clone()),
                };
                if restart && final_result.is_ok() {
                    manager.borrow_mut().reap_or_kill_owned();
                    match manager.borrow_mut().start() {
                        Ok(()) => {
                            final_result = Ok("Syncthing 正在重启，等待 Web 接口就绪…".to_string());
                        }
                        Err(err) => {
                            final_result =
                                Err(format!("Syncthing 关闭成功，但重新启动失败：{err}"));
                        }
                    }
                }
                {
                    let mut st = state.borrow_mut();
                    st.action_busy = false;
                    st.next_refresh = Some(Instant::now());
                }
                win.set_syncthing_busy(false);
                match final_result {
                    Ok(msg) => {
                        toasts.show_toned("Syncthing 服务", &msg, "check", 2600, 1);
                        win.set_syncthing_service_status(SharedString::from(if restart {
                            "启动中…"
                        } else {
                            "未启动"
                        }));
                        win.set_syncthing_service_tone(if restart { 0 } else { 2 });
                        win.set_syncthing_status_message(SharedString::from(msg.as_str()));
                    }
                    Err(err) => {
                        toasts.show_toned("Syncthing 服务操作失败", &err, "error", 4600, 2);
                        win.set_syncthing_status_message(SharedString::from(err.as_str()));
                    }
                }
            }
        }
    }

    let due = {
        let st = state.borrow();
        st.active_tab
            && !st.action_busy
            && st.rx.is_none()
            && st.next_refresh.map_or(true, |t| Instant::now() >= t)
    };
    if due {
        let input = syncthing_input_from_window(win, base_dir);
        if !start_syncthing_snapshot(state, input) {
            state.borrow_mut().next_refresh = Some(Instant::now() + Duration::from_secs(1));
        }
    }
}

fn apply_editor_geometry(window: &EditorWindow, cfg: &AppConfig) {
    let work = toast::screen_work_area();
    let scale = window.window().scale_factor().max(0.5);
    let max_w = (work.right - work.left).max(1);
    let max_h = (work.bottom - work.top).max(1);
    let min_w = ((520.0 * scale).round() as i32).clamp(1, max_w);
    let min_h = ((380.0 * scale).round() as i32).clamp(1, max_h);
    let default_w = ((680.0 * scale).round() as i32).clamp(min_w.min(max_w), max_w);
    let default_h = ((480.0 * scale).round() as i32).clamp(min_h.min(max_h), max_h);
    let w = cfg
        .editor_window_w
        .map(|v| v.clamp(min_w, max_w))
        .unwrap_or(default_w);
    let h = cfg
        .editor_window_h
        .map(|v| v.clamp(min_h, max_h))
        .unwrap_or(default_h);
    window
        .window()
        .set_size(slint::PhysicalSize::new(w as u32, h as u32));
    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);
    let x = (work.left + (work.right - work.left - w) / 2).clamp(work.left, max_x);
    let y = (work.top + (work.bottom - work.top - h) / 2).clamp(work.top, max_y);
    window.window().set_position(PhysicalPosition::new(x, y));
}

fn save_editor_geometry(window: &EditorWindow, cfg: &Rc<RefCell<AppConfig>>, base_dir: &Path) {
    let size = window.window().size();
    if size.width >= 300 && size.height >= 200 {
        let mut cfg_now = cfg.borrow_mut();
        let w = size.width as i32;
        let h = size.height as i32;
        if cfg_now.editor_window_w != Some(w) || cfg_now.editor_window_h != Some(h) {
            cfg_now.editor_window_w = Some(w);
            cfg_now.editor_window_h = Some(h);
            let _ = cfg_now.save(base_dir);
        }
    }
}

fn build_editor_window(
    close_flag: &Rc<Cell<bool>>,
    action: &Rc<Cell<EditorAction>>,
) -> Result<EditorWindow, String> {
    let window = EditorWindow::new().map_err(|e| format!("无法创建编辑窗口：{e}"))?;
    theme::apply_to_editor(&window, &theme::snapshot());
    {
        let action = Rc::clone(action);
        window.on_cancel_clicked(move || action.set(EditorAction::Cancel));
    }
    {
        let action = Rc::clone(action);
        window.on_save_clicked(move || action.set(EditorAction::SaveAndCopy));
    }
    {
        let action = Rc::clone(action);
        window.on_save_txt_clicked(move || action.set(EditorAction::SaveTxt));
    }
    {
        let close_flag = Rc::clone(close_flag);
        let weak = window.as_weak();
        window.window().on_close_requested(move || {
            close_flag.set(true);
            if let Some(win) = weak.upgrade() {
                let _ = win.hide();
            }
            CloseRequestResponse::HideWindow
        });
    }
    Ok(window)
}

/// 启动后预创建隐藏编辑窗口（屏幕外 show→hide），首次打开也能秒开；关闭只隐藏不销毁。
fn prewarm_editor_window(
    slot: &Rc<RefCell<Option<EditorWindow>>>,
    close_flag: &Rc<Cell<bool>>,
    action: &Rc<Cell<EditorAction>>,
    toasts: &Rc<ToastManager>,
) {
    if slot.borrow().is_some() {
        return;
    }
    let Ok(window) = build_editor_window(close_flag, action) else {
        return;
    };
    window
        .window()
        .set_position(PhysicalPosition::new(-32000, -32000));
    if window.show().is_ok() {
        let _ = window.hide();
    }
    let mut guard = slot.borrow_mut();
    if guard.is_none() {
        *guard = Some(window);
    } else {
        let _ = toasts;
    }
    drop(guard);
    // 预创建完成后立即回收冷工作集；窗口实例保留以维持首次点击秒开。
    theme::trim_working_set();
}

/// 按需打开剪贴板独立编辑窗口：首次打开前已预创建隐藏实例，之后复用并置前；
/// 每次打开恢复上次大小并主动聚焦文本输入框，点击「保存并复制 / 保存为 TXT」均可一键完成。
fn open_editor_window(
    slot: &Rc<RefCell<Option<EditorWindow>>>,
    close_flag: &Rc<Cell<bool>>,
    action: &Rc<Cell<EditorAction>>,
    text: &str,
    toasts: &Rc<ToastManager>,
    cfg: &Rc<RefCell<AppConfig>>,
) {
    let mut guard = slot.borrow_mut();
    close_flag.set(false);
    if guard.is_none() {
        match build_editor_window(close_flag, action) {
            Ok(window) => *guard = Some(window),
            Err(err) => {
                drop(guard);
                toasts.show_toned("编辑窗口创建失败", &err, "error", 3600, 2);
                return;
            }
        }
    }
    let Some(window) = guard.as_ref() else { return };
    let snap = cfg.borrow().clone();
    window.set_edit_text(SharedString::from(text));
    apply_editor_geometry(window, &snap);
    if let Err(err) = window.show() {
        drop(guard);
        toasts.show_toned(
            "编辑窗口打开失败",
            &format!("无法显示编辑窗口：{err}"),
            "error",
            3600,
            2,
        );
        return;
    }
    apply_editor_geometry(window, &snap);
    let req = window.get_focus_request().wrapping_add(1);
    window.set_focus_request(req);
    theme::apply_dwm_round_corners(window);
    theme::bring_window_to_front(window);
    theme::apply_default_window_icon(window);
    let weak = window.as_weak();
    Timer::single_shot(Duration::from_millis(120), move || {
        if let Some(win) = weak.upgrade() {
            theme::bring_window_to_front(&win);
            let req = win.get_focus_request().wrapping_add(1);
            win.set_focus_request(req);
            theme::apply_default_window_icon(&win);
        }
    });
}

fn build_reply_window(
    close_flag: &Rc<Cell<bool>>,
    send_flag: &Rc<Cell<bool>>,
) -> Result<ReplyWindow, String> {
    let window = ReplyWindow::new().map_err(|e| format!("无法创建回复窗口：{e}"))?;
    theme::apply_to_reply(&window, &theme::snapshot());
    {
        let send_flag = Rc::clone(send_flag);
        window.on_send_clicked(move || send_flag.set(true));
    }
    {
        let close_flag = Rc::clone(close_flag);
        window.on_cancel_clicked(move || close_flag.set(true));
    }
    {
        let close_flag = Rc::clone(close_flag);
        let weak = window.as_weak();
        window.window().on_close_requested(move || {
            close_flag.set(true);
            if let Some(win) = weak.upgrade() {
                let _ = win.hide();
            }
            CloseRequestResponse::HideWindow
        });
    }
    Ok(window)
}

fn apply_reply_geometry(window: &ReplyWindow) {
    let work = toast::screen_work_area();
    let scale = window.window().scale_factor().max(0.5);
    let max_w = (work.right - work.left).max(1);
    let max_h = (work.bottom - work.top).max(1);
    let w = ((460.0 * scale).round() as i32).clamp(1, max_w);
    let h = ((280.0 * scale).round() as i32).clamp(1, max_h);
    window
        .window()
        .set_size(slint::PhysicalSize::new(w as u32, h as u32));
    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);
    let x = (work.left + (work.right - work.left - w) / 2).clamp(work.left, max_x);
    let y = (work.top + (work.bottom - work.top - h) / 2).clamp(work.top, max_y);
    window.window().set_position(PhysicalPosition::new(x, y));
}

fn open_reply_window(
    slot: &Rc<RefCell<Option<ReplyWindow>>>,
    close_flag: &Rc<Cell<bool>>,
    send_flag: &Rc<Cell<bool>>,
    pending: &PendingReply,
    toasts: &Rc<ToastManager>,
) {
    let mut guard = slot.borrow_mut();
    close_flag.set(false);
    send_flag.set(false);
    if guard.is_none() {
        match build_reply_window(close_flag, send_flag) {
            Ok(window) => *guard = Some(window),
            Err(err) => {
                drop(guard);
                toasts.show_toned("回复窗口创建失败", &err, "error", 3600, 2);
                return;
            }
        }
    }
    let Some(window) = guard.as_ref() else { return };
    window.set_context_title(SharedString::from(pending.context_title.as_str()));
    window.set_context_body(SharedString::from(pending.context_body.as_str()));
    window.set_reply_text(SharedString::from(""));
    apply_reply_geometry(window);
    if let Err(err) = window.show() {
        drop(guard);
        toasts.show_toned(
            "回复窗口打开失败",
            &format!("无法显示回复窗口：{err}"),
            "error",
            3600,
            2,
        );
        return;
    }
    apply_reply_geometry(window);
    let req = window.get_focus_request().wrapping_add(1);
    window.set_focus_request(req);
    theme::apply_dwm_round_corners(window);
    theme::bring_window_to_front(window);
    theme::apply_default_window_icon(window);
    let weak = window.as_weak();
    Timer::single_shot(Duration::from_millis(120), move || {
        if let Some(win) = weak.upgrade() {
            theme::bring_window_to_front(&win);
            let req = win.get_focus_request().wrapping_add(1);
            win.set_focus_request(req);
            theme::apply_default_window_icon(&win);
        }
    });
}

/// 原生 Windows 文件夹选择框（IFileOpenDialog + FOS_PICKFOLDERS）
#[cfg(windows)]
fn pick_folder_dialog() -> Option<String> {
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr == S_OK || hr == S_FALSE;
        let result = (|| -> Option<String> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
            let options = dialog.GetOptions().ok()?;
            dialog.SetOptions(options | FOS_PICKFOLDERS).ok()?;
            dialog.Show(None).ok()?;
            let item = dialog.GetResult().ok()?;
            let display = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let text = display.to_string().ok();
            CoTaskMemFree(Some(display.0 as *const core::ffi::c_void));
            text.filter(|s| !s.trim().is_empty())
        })();
        if should_uninit {
            CoUninitialize();
        }
        let _ = RPC_E_CHANGED_MODE;
        result
    }
}

#[cfg(not(windows))]
fn pick_folder_dialog() -> Option<String> {
    None
}

/// 原生 Windows 文件选择框（用于 scrcpy.exe / adb.exe / syncthing.exe / kdeconnect-cli.exe）
#[cfg(windows)]
fn pick_file_dialog(kind: &str) -> Option<String> {
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::core::w;
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr == S_OK || hr == S_FALSE;
        let result = (|| -> Option<String> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
            let options = dialog.GetOptions().ok()?;
            dialog.SetOptions(options | FOS_FORCEFILESYSTEM).ok()?;
            let filters = [
                COMDLG_FILTERSPEC {
                    pszName: w!("可执行文件 (*.exe)"),
                    pszSpec: w!("*.exe"),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("所有文件 (*.*)"),
                    pszSpec: w!("*.*"),
                },
            ];
            let _ = dialog.SetFileTypes(&filters);
            let title = match kind {
                "adb" => w!("选择 adb.exe"),
                "syncthing" => w!("选择 syncthing.exe"),
                "kdecli" => w!("选择 kdeconnect-cli.exe"),
                _ => w!("选择 scrcpy.exe"),
            };
            let _ = dialog.SetTitle(title);
            dialog.Show(None).ok()?;
            let item = dialog.GetResult().ok()?;
            let display = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let text = display.to_string().ok();
            CoTaskMemFree(Some(display.0 as *const core::ffi::c_void));
            text.filter(|s| !s.trim().is_empty())
        })();
        if should_uninit {
            CoUninitialize();
        }
        let _ = RPC_E_CHANGED_MODE;
        result
    }
}

#[cfg(not(windows))]
fn pick_file_dialog(_kind: &str) -> Option<String> {
    None
}

/// 原生 Windows「另存为 TXT」文件保存框（IFileSaveDialog）
#[cfg(windows)]
fn pick_save_txt_dialog(default_name: &str) -> Option<String> {
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FileSaveDialog, IFileSaveDialog,
        SIGDN_FILESYSPATH,
    };
    use windows::core::{HSTRING, PCWSTR, w};
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr == S_OK || hr == S_FALSE || hr == RPC_E_CHANGED_MODE;
        let result = (|| -> Option<String> {
            let dialog: IFileSaveDialog =
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL).ok()?;
            let options = dialog.GetOptions().ok()?;
            dialog
                .SetOptions(options | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)
                .ok()?;
            let filters = [COMDLG_FILTERSPEC {
                pszName: w!("文本文件 (*.txt)"),
                pszSpec: w!("*.txt"),
            }];
            dialog.SetFileTypes(&filters).ok()?;
            dialog.SetDefaultExtension(w!("txt")).ok()?;
            let name = HSTRING::from(default_name);
            dialog.SetFileName(PCWSTR(name.as_ptr())).ok()?;
            dialog.Show(None).ok()?;
            let item = dialog.GetResult().ok()?;
            let display = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let text = display.to_string().ok();
            CoTaskMemFree(Some(display.0 as *const core::ffi::c_void));
            text.filter(|s| !s.trim().is_empty())
        })();
        if should_uninit && hr != RPC_E_CHANGED_MODE {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
fn pick_save_txt_dialog(_default_name: &str) -> Option<String> {
    None
}

// ───────────────────────── TXT 编辑器 / Windows 默认 .txt 关联 ─────────────────────────

const TXT_EDITOR_APP_NAME: &str = "MD3 Notify";
const TXT_EDITOR_PROG_ID: &str = "MD3Notify.Text";

fn parse_txt_editor_arg(args: &[String]) -> Option<PathBuf> {
    let first = args.first()?;
    if first == "--edit-txt" {
        return args
            .get(1)
            .map(|s| PathBuf::from(s.trim_matches('"')))
            .filter(|p| !p.as_os_str().is_empty());
    }
    if let Some(rest) = first.strip_prefix("--edit-txt=") {
        let rest = rest.trim().trim_matches('"');
        if !rest.is_empty() {
            return Some(PathBuf::from(rest));
        }
    }
    // 直接通过「打开方式」或拖拽 exe 调用：仅一个文件路径参数
    if args.len() == 1 && !first.starts_with('-') {
        let s = first.trim_matches('"');
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

fn decode_text_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{
            CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar,
        };
        unsafe {
            let len = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
            if len > 0 {
                let mut buf = vec![0u16; len as usize];
                let n = MultiByteToWideChar(
                    CP_ACP,
                    MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
                    bytes,
                    Some(&mut buf),
                );
                if n > 0 {
                    return String::from_utf16_lossy(&buf[..n as usize]);
                }
            }
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// TXT 统一以 UTF-8 with BOM 保存，兼容记事本及常见中文编辑器。
fn encode_txt_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 3);
    out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    out.extend_from_slice(text.as_bytes());
    out
}

#[cfg(windows)]
fn show_error_message(title: &str, message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;
    let text = HSTRING::from(message);
    let caption = HSTRING::from(title);
    unsafe {
        let _ = MessageBoxW(None, &text, &caption, MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_error_message(title: &str, message: &str) {
    eprintln!("{title}: {message}");
}

/// 独立 TXT 编辑模式：供 Windows 文件关联 / Open With 调用；不启动托盘、监听与通知服务。
fn run_txt_editor_cli_mode(
    cfg: &AppConfig,
    path: PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) => {
            show_error_message(
                "无法打开 TXT 文件",
                &format!("读取 {} 失败：{err}", path.display()),
            );
            return Ok(());
        }
    };
    let text = decode_text_bytes(&bytes);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let close_flag = Rc::new(Cell::new(false));
    let action = Rc::new(Cell::new(EditorAction::None));
    let window = build_editor_window(&close_flag, &action)?;
    window.set_file_mode(true);
    window.set_file_name(SharedString::from(file_name));
    window.set_edit_text(SharedString::from(text.as_str()));
    apply_editor_geometry(&window, cfg);
    if let Err(err) = window.show() {
        show_error_message("无法打开文本编辑器", &format!("{err}"));
        return Ok(());
    }
    apply_editor_geometry(&window, cfg);
    let req = window.get_focus_request().wrapping_add(1);
    window.set_focus_request(req);
    theme::apply_dwm_round_corners(&window);
    theme::bring_window_to_front(&window);
    theme::apply_default_window_icon(&window);
    {
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_millis(120), move || {
            if let Some(win) = weak.upgrade() {
                theme::bring_window_to_front(&win);
                let req = win.get_focus_request().wrapping_add(1);
                win.set_focus_request(req);
                theme::apply_default_window_icon(&win);
            }
        });
    }

    let poll = Timer::default();
    let poll_window = window.as_weak();
    let poll_action = Rc::clone(&action);
    let poll_close = Rc::clone(&close_flag);
    let poll_path = path.clone();
    poll.start(TimerMode::Repeated, Duration::from_millis(40), move || {
        if poll_close.replace(false) {
            let _ = slint::quit_event_loop();
            return;
        }
        match poll_action.replace(EditorAction::None) {
            EditorAction::Cancel => {
                let _ = slint::quit_event_loop();
            }
            EditorAction::SaveAndCopy => {
                let Some(win) = poll_window.upgrade() else {
                    return;
                };
                let text = win.get_edit_text().to_string();
                match std::fs::write(&poll_path, encode_txt_bytes(&text)) {
                    Ok(()) => {
                        win.set_status_text(SharedString::from(format!(
                            "已保存：{}",
                            chrono::Local::now().format("%H:%M:%S")
                        )));
                    }
                    Err(err) => show_error_message(
                        "保存 TXT 失败",
                        &format!("写入 {} 失败：{err}", poll_path.display()),
                    ),
                }
            }
            EditorAction::SaveTxt => {
                let Some(win) = poll_window.upgrade() else {
                    return;
                };
                let text = win.get_edit_text().to_string();
                let default_name = poll_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "文本文档.txt".to_string());
                if let Some(save_path) = pick_save_txt_dialog(&default_name) {
                    match std::fs::write(&save_path, encode_txt_bytes(&text)) {
                        Ok(()) => {
                            let _ = slint::quit_event_loop();
                        }
                        Err(err) => show_error_message(
                            "另存为 TXT 失败",
                            &format!("写入 {save_path} 失败：{err}"),
                        ),
                    }
                }
            }
            EditorAction::None => {}
        }
    });
    let _ = slint::run_event_loop_until_quit();
    poll.stop();
    Ok(())
}

#[cfg(windows)]
fn reg_write_bytes(
    subkey: &str,
    name: &str,
    data: Option<&[u8]>,
    kind: windows::Win32::System::Registry::REG_VALUE_TYPE,
) -> Result<(), String> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, RegCloseKey, RegCreateKeyW, RegSetValueExW,
    };
    use windows::core::{HSTRING, PCWSTR};
    unsafe {
        let mut hkey = HKEY::default();
        let sub_w = HSTRING::from(subkey);
        let err = RegCreateKeyW(HKEY_CURRENT_USER, &sub_w, &mut hkey);
        if err.0 != 0 {
            return Err(format!("写入注册表失败（{subkey}）：错误码 {}", err.0));
        }
        let name_w = HSTRING::from(name);
        let name_ptr = if name.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(name_w.as_ptr())
        };
        let err = RegSetValueExW(hkey, name_ptr, None, kind, data);
        let _ = RegCloseKey(hkey);
        if err.0 != 0 {
            return Err(format!(
                "写入注册表失败（{subkey}\\{name}）：错误码 {}",
                err.0
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn reg_write_sz(subkey: &str, name: &str, value: &str) -> Result<(), String> {
    use windows::Win32::System::Registry::REG_SZ;
    let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = unsafe {
        std::slice::from_raw_parts(
            wide.as_ptr() as *const u8,
            wide.len() * std::mem::size_of::<u16>(),
        )
    };
    reg_write_bytes(subkey, name, Some(bytes), REG_SZ)
}

/// 在 HKCU 注册 MD3 Notify 文本编辑器（不篡改受保护的 UserChoice）。
#[cfg(windows)]
fn register_txt_editor_association() -> Result<(), String> {
    use windows::Win32::System::Registry::REG_NONE;
    let exe = std::env::current_exe()
        .map_err(|e| format!("获取程序路径失败：{e}"))?
        .to_string_lossy()
        .to_string();
    let command = format!("\"{exe}\" --edit-txt \"%1\"");
    let icon = format!("\"{exe}\",0");
    reg_write_sz(r"Software\Classes\MD3Notify.Text", "", "TXT 文本文件")?;
    reg_write_sz(
        r"Software\Classes\MD3Notify.Text",
        "FriendlyTypeName",
        "TXT 文本文件",
    )?;
    reg_write_sz(
        r"Software\Classes\MD3Notify.Text",
        "Application",
        "md3-notify.exe",
    )?;
    reg_write_sz(r"Software\Classes\MD3Notify.Text\DefaultIcon", "", &icon)?;
    reg_write_sz(
        r"Software\Classes\MD3Notify.Text\shell\open\command",
        "",
        &command,
    )?;
    reg_write_bytes(
        r"Software\Classes\.txt\OpenWithProgids",
        TXT_EDITOR_PROG_ID,
        None,
        REG_NONE,
    )?;
    reg_write_sz(
        r"Software\Classes\Applications\md3-notify.exe",
        "FriendlyAppName",
        "MD3 Notify 文本编辑器",
    )?;
    reg_write_sz(
        r"Software\Classes\Applications\md3-notify.exe\shell\open\command",
        "",
        &command,
    )?;
    reg_write_sz(
        r"Software\Classes\Applications\md3-notify.exe\SupportedTypes",
        ".txt",
        "",
    )?;
    reg_write_sz(
        r"Software\MD3Notify\Capabilities",
        "ApplicationName",
        TXT_EDITOR_APP_NAME,
    )?;
    reg_write_sz(
        r"Software\MD3Notify\Capabilities",
        "ApplicationDescription",
        "MD3 Notify 文本查看器与编辑器",
    )?;
    reg_write_sz(
        r"Software\MD3Notify\Capabilities\FileAssociations",
        ".txt",
        TXT_EDITOR_PROG_ID,
    )?;
    reg_write_sz(
        r"Software\RegisteredApplications",
        TXT_EDITOR_APP_NAME,
        r"Software\MD3Notify\Capabilities",
    )?;
    Ok(())
}

#[cfg(not(windows))]
fn register_txt_editor_association() -> Result<(), String> {
    Err("仅 Windows 支持 TXT 文件关联".to_string())
}

/// 查询当前 Windows .txt 默认程序可执行文件路径。
#[cfg(windows)]
fn query_default_txt_exe() -> Option<String> {
    use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
    use windows::core::{PCWSTR, PWSTR};
    unsafe {
        let mut len = 0u32;
        let _ = AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            windows::core::w!(".txt"),
            PCWSTR::null(),
            None,
            &mut len,
        );
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let mut out_len = buf.len() as u32;
        let hr = AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            windows::core::w!(".txt"),
            PCWSTR::null(),
            Some(PWSTR(buf.as_mut_ptr())),
            &mut out_len,
        );
        if hr.0 >= 0 && out_len > 0 {
            let take = (out_len as usize).saturating_sub(1);
            let value = String::from_utf16_lossy(&buf[..take]);
            if !value.trim().is_empty() {
                return Some(value);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn query_default_txt_exe() -> Option<String> {
    None
}

pub fn txt_association_status() -> String {
    let Some(exe) = query_default_txt_exe() else {
        return "尚未设置默认 TXT 程序；点击「设为默认」注册后按系统提示选择".to_string();
    };
    let name = Path::new(&exe)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| exe.clone());
    if name.to_ascii_lowercase().contains("md3-notify") {
        "当前已关联：MD3 Notify 文本编辑器".to_string()
    } else {
        format!("当前默认：{name}；点击「设为默认」后按系统提示切换")
    }
}

#[cfg(windows)]
fn open_txt_default_settings_impl() -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::w;
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:defaultapps"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (result.0 as isize) > 32 {
        Ok(())
    } else {
        Err("无法打开 Windows 默认应用设置".to_string())
    }
}

#[cfg(windows)]
fn open_txt_association_ui_impl() -> Result<(), String> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Shell::{
        ApplicationAssociationRegistrationUI, IApplicationAssociationRegistrationUI,
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let ui: IApplicationAssociationRegistrationUI = CoCreateInstance(
            &ApplicationAssociationRegistrationUI,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .map_err(|e| format!("无法打开系统默认程序界面：{e}"))?;
        ui.LaunchAdvancedAssociationUI(windows::core::w!("MD3 Notify"))
            .map_err(|e| format!("Windows 默认程序界面调用失败：{e}"))?;
    }
    Ok(())
}

pub fn set_default_txt_editor() -> Result<(), String> {
    register_txt_editor_association()?;
    #[cfg(windows)]
    {
        if open_txt_association_ui_impl().is_ok() {
            return Ok(());
        }
        return open_txt_default_settings_impl()
            .map_err(|e| format!("已注册，但无法自动打开系统默认程序界面：{e}"));
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

pub fn open_txt_default_apps_settings() -> Result<(), String> {
    #[cfg(windows)]
    {
        open_txt_default_settings_impl()
    }
    #[cfg(not(windows))]
    {
        Err("仅 Windows 支持默认应用设置".to_string())
    }
}

/// 用系统默认程序打开文件（无控制台黑框）
#[cfg(windows)]
fn open_path_with_default(path: &str) -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::HSTRING;
    let wide = HSTRING::from(path);
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &wide,
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    (result.0 as isize) > 32
}

#[cfg(not(windows))]
fn open_path_with_default(_path: &str) -> bool {
    false
}

/// 把剪贴板文本写成带 UTF-8 BOM 的临时 TXT，并交给系统默认 .txt 程序打开。
fn open_clipboard_as_txt(text: &str, toasts: &Rc<ToastManager>) {
    let dir = std::env::temp_dir().join("md3-notify-clipboard");
    if let Err(err) = std::fs::create_dir_all(&dir) {
        toasts.show_toned(
            "打开 TXT 失败",
            &format!("无法创建临时目录：{err}"),
            "error",
            4200,
            2,
        );
        return;
    }
    let now = chrono::Local::now();
    let path = dir.join(format!(
        "剪贴板_{}_{}.txt",
        now.format("%Y%m%d_%H%M%S"),
        now.timestamp_subsec_millis()
    ));
    let mut body = String::with_capacity(text.len() + 3);
    body.push('\u{feff}');
    body.push_str(text);
    if let Err(err) = std::fs::write(&path, body.as_bytes()) {
        toasts.show_toned(
            "打开 TXT 失败",
            &format!("写入临时 TXT 失败：{err}"),
            "error",
            4200,
            2,
        );
        return;
    }
    if !open_path_with_default(&path.to_string_lossy()) {
        toasts.show_toned(
            "打开 TXT 失败",
            "系统没有可用的 .txt 默认程序，请先在 Windows 设置中关联记事本",
            "error",
            4600,
            2,
        );
    }
}

#[cfg(windows)]
fn open_notification_settings() {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::w;
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:notifications"),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(not(windows))]
fn open_notification_settings() {}

fn rebuild_folder_watcher(slot: &mut Option<FolderWatchHandle>, cfg: &AppConfig) {
    if cfg.watch_folders_enabled {
        *slot = FolderWatchHandle::start(&cfg.watch_folders, cfg.watch_folders_include_subdirs)
            .ok()
            .flatten();
    } else {
        *slot = None;
    }
}

fn center_settings_window(window: &SettingsWindow, cfg: &AppConfig) {
    let work = toast::screen_work_area();
    let scale = window.window().scale_factor().max(0.5);
    runtime_env::log_window_scale(&app_base_dir(), "settings", scale);
    let max_w = (work.right - work.left).max(1);
    let max_h = (work.bottom - work.top).max(1);
    let min_w = ((680.0 * scale).round() as i32).clamp(1, max_w);
    let min_h = ((500.0 * scale).round() as i32).clamp(1, max_h);
    let default_w = ((760.0 * scale).round() as i32).clamp(min_w.min(max_w), max_w);
    let default_h = ((620.0 * scale).round() as i32).clamp(min_h.min(max_h), max_h);
    let w = cfg
        .settings_window_w
        .map(|v| v.clamp(min_w, max_w))
        .unwrap_or(default_w);
    let h = cfg
        .settings_window_h
        .map(|v| v.clamp(min_h, max_h))
        .unwrap_or(default_h);
    window
        .window()
        .set_size(slint::PhysicalSize::new(w as u32, h as u32));
    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);
    let x = (work.left + (work.right - work.left - w) / 2).clamp(work.left, max_x);
    let y = (work.top + (work.bottom - work.top - h) / 2).clamp(work.top, max_y);
    window.window().set_position(PhysicalPosition::new(x, y));
}

/// 后台异步读取 `adb devices -l` 并更新设置页设备下拉与状态（打开设置页时自动调用一次）。
fn trigger_adb_refresh(win: &SettingsWindow, aux: &Rc<RefCell<SettingsAuxState>>) {
    let adb_path = win.get_adb_path().to_string();
    let scrcpy_path = win.get_scrcpy_exe_path().to_string();
    let serial = win.get_primary_serial().to_string();
    let base = app_base_dir();
    let mut st = aux.borrow_mut();
    if st.adb_loading {
        return;
    }
    st.adb_generation = st.adb_generation.wrapping_add(1);
    let generation = st.adb_generation;
    st.adb_loading = true;
    st.adb_devices.clear();
    let (tx, rx) = mpsc::channel::<(u64, Result<Vec<AdbDevice>, String>)>();
    st.adb_rx = Some(rx);
    drop(st);
    win.set_adb_loading(true);
    win.set_adb_device_count(0);
    win.set_adb_status(SharedString::from("正在读取 adb devices -l…"));
    win.set_adb_device_labels(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
    win.set_adb_device_index(-1);
    let _ = std::thread::Builder::new()
        .name("settings-adb".to_string())
        .spawn(move || {
            let devices = scrcpy::list_adb_devices_with(&adb_path, &scrcpy_path, &base, &serial);
            let result = if devices.is_empty() {
                Err("未检测到设备，请检查 USB 调试 / 无线调试或 adb 路径".to_string())
            } else {
                Ok(devices)
            };
            let _ = tx.send((generation, result));
        });
    let _ = generation;
}

/// 关于页「检查更新」：后台线程通过 WinHTTP 请求 GitHub Releases latest，
/// 结果由设置页轮询定时器消费并更新 UI。
fn trigger_update_check(win: &SettingsWindow, aux: &Rc<RefCell<SettingsAuxState>>) {
    {
        let mut st = aux.borrow_mut();
        if st.update_checking {
            return;
        }
        st.update_checking = true;
        let (tx, rx) = mpsc::channel::<Result<update_check::CheckOutcome, String>>();
        st.update_rx = Some(rx);
        drop(st);
        let spawn = std::thread::Builder::new()
            .name("update-check".to_string())
            .spawn(move || {
                let result = update_check::check_for_update(env!("CARGO_PKG_VERSION"));
                let _ = tx.send(result);
            });
        if spawn.is_err() {
            let mut st = aux.borrow_mut();
            st.update_checking = false;
            st.update_rx = None;
            drop(st);
            win.set_update_checking(false);
            win.set_update_available(false);
            win.set_update_status(SharedString::from("检查更新失败：无法启动检查线程"));
            return;
        }
    }
    win.set_update_checking(true);
    win.set_update_available(false);
    win.set_update_status(SharedString::from("正在检查更新…"));
    win.set_update_release_url(SharedString::from(""));
}

/// 按需创建设置窗口（仅点击托盘「设置」时调用）；关闭后由 poll_timer 释放引用。
#[allow(clippy::too_many_arguments)]
fn open_settings_window(
    slot: &Rc<RefCell<Option<SettingsWindow>>>,
    close_flag: &Rc<Cell<bool>>,
    action: &Rc<Cell<SettingsAction>>,
    kde_state: &Rc<RefCell<KdeDeviceState>>,
    aux: &Rc<RefCell<SettingsAuxState>>,
    syncthing_page: &Rc<RefCell<SyncthingPageState>>,
    syncthing: &Rc<RefCell<SyncthingManager>>,
    self_copied: &Rc<RefCell<Option<String>>>,
    cfg: &Rc<RefCell<AppConfig>>,
    toasts: &Rc<ToastManager>,
    notif_handle: &Rc<NotifWatchHandle>,
    kde_builtin: &Rc<RefCell<Option<KdeService>>>,
    kde_builtin_status: &Rc<RefCell<String>>,
    kde_ipc_port: u16,
    base_dir: &Path,
) {
    let mut guard = slot.borrow_mut();
    close_flag.set(false);
    if let Some(window) = guard.as_ref() {
        if let Err(err) = window.show() {
            drop(guard);
            toasts.show_toned(
                "设置窗口打开失败",
                &format!("无法显示设置窗口：{err}"),
                "error",
                3600,
                2,
            );
            return;
        }
        theme::apply_dwm_round_corners(window);
        theme::bring_window_to_front(window);
        theme::apply_default_window_icon(window);
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_millis(120), move || {
            if let Some(win) = weak.upgrade() {
                theme::bring_window_to_front(&win);
                theme::apply_default_window_icon(&win);
            }
        });
        let snap = cfg.borrow().clone();
        window.set_follow_system_font(snap.follow_system_font);
        window.set_system_font_option_visible(cfg!(windows));
        window.set_theme_mode_index(theme_presets::theme_mode_index(&snap.theme_mode));
        window.set_theme_preset_index(theme_presets::preset_index(&snap.theme_preset));
        settings::apply_runtime_status(
            window,
            &snap,
            &notif_handle.status_text(),
            notif_handle.status_code(),
        );
        sync_kde_builtin_ui(window, kde_builtin.borrow().as_ref(), &snap, base_dir);
        trigger_adb_refresh(window, aux);
        return;
    }
    let window = match SettingsWindow::new() {
        Ok(window) => window,
        Err(err) => {
            drop(guard);
            toasts.show_toned(
                "设置窗口创建失败",
                &format!("无法创建设置窗口：{err}"),
                "error",
                3600,
                2,
            );
            return;
        }
    };
    settings_spring::install(&window);
    loading_shapes::install_settings(&window);
    theme::apply_to_settings(&window, &theme::snapshot());
    let startup_cfg = cfg.borrow().clone();
    settings::populate_window(&window, &startup_cfg, tray::autostart_enabled());
    window.set_txt_association_status(SharedString::from(txt_association_status()));
    settings::apply_runtime_status(
        &window,
        &startup_cfg,
        &notif_handle.status_text(),
        notif_handle.status_code(),
    );
    reset_kde_state(kde_state);
    reset_syncthing_page_state(syncthing_page);
    sync_kde_builtin_ui(
        &window,
        kde_builtin.borrow().as_ref(),
        &startup_cfg,
        base_dir,
    );
    trigger_adb_refresh(&window, aux);
    window.set_update_checking(false);
    window.set_update_available(false);
    window.set_update_status(SharedString::from("点「检查更新」获取最新版本"));
    window.set_update_release_url(SharedString::from(""));

    // 关于页：后台检查更新
    {
        let update_aux = Rc::clone(aux);
        let update_weak = window.as_weak();
        window.on_check_update(move || {
            if let Some(win) = update_weak.upgrade() {
                trigger_update_check(&win, &update_aux);
            }
        });
    }
    // 关于页：打开外部项目/开源引用链接（仅允许 https）
    {
        let toasts = Rc::clone(toasts);
        window.on_open_url(move |url| {
            let url = url.to_string();
            if !url.starts_with("https://") {
                return;
            }
            if let Err(err) = sunshine::open_url(&url) {
                toasts.show_toned(
                    "打开链接失败",
                    &format!("无法打开 {url}：{err}"),
                    "error",
                    3600,
                    2,
                );
            }
        });
    }
    // 关于页：优先打开本机安装目录的 THIRD_PARTY_NOTICES.md，缺失时回退到项目仓库地址
    {
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        window.on_open_third_party_notices(move || {
            let mut candidates = Vec::new();
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    candidates.push(dir.join("THIRD_PARTY_NOTICES.md"));
                }
            }
            candidates.push(base_dir.join("THIRD_PARTY_NOTICES.md"));
            for path in candidates {
                if path.exists() && open_path_with_default(&path.to_string_lossy()) {
                    return;
                }
            }
            let url = "https://github.com/fantasy467/md3-notify-windows/blob/main/THIRD_PARTY_NOTICES.md";
            if let Err(err) = sunshine::open_url(url) {
                toasts.show_toned("打开许可声明失败", &format!("无法打开 {url}：{err}"), "error", 3600, 2);
            }
        });
    }

    // 底部按钮：取消 / 应用 / 保存
    {
        let action = Rc::clone(action);
        window.on_cancel_clicked(move || action.set(SettingsAction::Cancel));
    }
    {
        let action = Rc::clone(action);
        window.on_apply_clicked(move || action.set(SettingsAction::Apply));
    }
    {
        let action = Rc::clone(action);
        window.on_save_clicked(move || action.set(SettingsAction::Save));
    }

    let weak = window.as_weak();

    // 跟随系统界面字体：切换后即时持久化，重启应用生效（不热加载字体图集）
    {
        let cfg = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_follow_system_font_toggled(move |enabled| {
            let mut c = cfg.borrow_mut();
            if c.follow_system_font == enabled {
                return;
            }
            c.follow_system_font = enabled;
            if let Err(err) = c.save(&base_dir) {
                c.follow_system_font = !enabled;
                drop(c);
                if let Some(win) = weak.upgrade() {
                    win.set_follow_system_font(!enabled);
                }
                toasts.show_toned(
                    "保存字体设置失败",
                    &format!("写入 md3_config.json 失败：{err}"),
                    "error",
                    3600,
                    2,
                );
            } else {
                drop(c);
                toasts.show_toned(
                    "系统字体设置已保存",
                    if enabled {
                        "重启应用后生效"
                    } else {
                        "重启应用后恢复默认字体"
                    },
                    "设置",
                    2200,
                    0,
                );
            }
        });
    }

    // 新手教程折叠状态：点击收起/展开后即时持久化，下次打开设置页保持相同状态
    {
        let cfg = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_guide_collapsed_changed(move |which, collapsed| {
            let mut c = cfg.borrow_mut();
            let previous = match which {
                0 => std::mem::replace(&mut c.guide_scrcpy_collapsed, collapsed),
                5 => std::mem::replace(&mut c.guide_kde_collapsed, collapsed),
                6 => std::mem::replace(&mut c.guide_syncthing_collapsed, collapsed),
                _ => return,
            };
            if previous == collapsed {
                return;
            }
            if let Err(err) = c.save(&base_dir) {
                match which {
                    0 => c.guide_scrcpy_collapsed = previous,
                    5 => c.guide_kde_collapsed = previous,
                    6 => c.guide_syncthing_collapsed = previous,
                    _ => {}
                }
                drop(c);
                if let Some(win) = weak.upgrade() {
                    match which {
                        0 => win.set_guide_scrcpy_collapsed(previous),
                        5 => win.set_guide_kde_collapsed(previous),
                        6 => win.set_guide_syncthing_collapsed(previous),
                        _ => {}
                    }
                }
                toasts.show_toned(
                    "保存教程折叠状态失败",
                    &format!("写入 md3_config.json 失败：{err}"),
                    "error",
                    3600,
                    2,
                );
            }
        });
    }

    // 外观与主题：点击深浅模式/主题色立即持久化并全局热生效，无需重启
    {
        let cfg = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_theme_mode_changed(move |idx| {
            let mode = theme_presets::theme_mode_at(idx);
            let mut c = cfg.borrow_mut();
            let old_mode = c.theme_mode.clone();
            if theme_presets::normalize_theme_mode(&old_mode) == mode {
                return;
            }
            c.theme_mode = mode.to_string();
            if let Err(err) = c.save(&base_dir) {
                c.theme_mode = old_mode.clone();
                drop(c);
                if let Some(win) = weak.upgrade() {
                    win.set_theme_mode_index(theme_presets::theme_mode_index(&old_mode));
                }
                toasts.show_toned(
                    "保存主题设置失败",
                    &format!("写入 md3_config.json 失败：{err}"),
                    "error",
                    3600,
                    2,
                );
            } else {
                let preset = c.theme_preset.clone();
                drop(c);
                theme::set_preferences(mode, &preset);
                let snap = theme::snapshot();
                if let Some(win) = weak.upgrade() {
                    theme::apply_to_settings(&win, &snap);
                }
            }
        });
    }
    {
        let cfg = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_theme_preset_changed(move |idx| {
            let preset_id = theme_presets::preset_id_at(idx);
            let mut c = cfg.borrow_mut();
            let old_preset = c.theme_preset.clone();
            if theme_presets::normalize_preset_id(&old_preset) == preset_id {
                return;
            }
            c.theme_preset = preset_id.to_string();
            if let Err(err) = c.save(&base_dir) {
                c.theme_preset = old_preset.clone();
                drop(c);
                if let Some(win) = weak.upgrade() {
                    win.set_theme_preset_index(theme_presets::preset_index(&old_preset));
                }
                toasts.show_toned(
                    "保存主题色失败",
                    &format!("写入 md3_config.json 失败：{err}"),
                    "error",
                    3600,
                    2,
                );
            } else {
                let mode = c.theme_mode.clone();
                drop(c);
                theme::set_preferences(&mode, preset_id);
                let snap = theme::snapshot();
                if let Some(win) = weak.upgrade() {
                    theme::apply_to_settings(&win, &snap);
                }
            }
        });
    }

    // 切换到 KDE Connect 标签页时才异步懒加载设备；切到 Syncthing 页时异步读取 REST 状态
    {
        let kde_state = Rc::clone(kde_state);
        let syncthing_page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        window.on_tab_changed(move |idx| {
            if idx == 5 {
                let cli = weak
                    .upgrade()
                    .map(|w| w.get_kdeconnect_cli_path().to_string())
                    .unwrap_or_default();
                start_kde_load(&kde_state, &weak, false, cli);
            }
            let mut st = syncthing_page.borrow_mut();
            st.active_tab = idx == 6;
            if idx == 6 {
                st.next_refresh = Some(Instant::now());
                if let Some(win) = weak.upgrade() {
                    win.set_syncthing_status_message(SharedString::from(
                        "正在读取 Syncthing 状态…",
                    ));
                }
            }
        });
    }
    {
        let kde_state = Rc::clone(kde_state);
        let weak = weak.clone();
        window.on_kde_refresh(move || {
            let cli = weak
                .upgrade()
                .map(|w| w.get_kdeconnect_cli_path().to_string())
                .unwrap_or_default();
            start_kde_load(&kde_state, &weak, true, cli);
        });
    }
    {
        let kde_state = Rc::clone(kde_state);
        let weak = weak.clone();
        window.on_kde_device_picked(move |idx| {
            let devices = kde_state.borrow().devices.clone();
            let Some(dev) = devices.get(idx.max(0) as usize) else {
                return;
            };
            if let Some(win) = weak.upgrade() {
                win.set_device_id(SharedString::from(dev.id.as_str()));
                win.set_device_label(SharedString::from(dev.name.as_str()));
            }
        });
    }

    // 文件夹监控「浏览添加…」：原生 Windows 文件夹选择框
    {
        let weak = weak.clone();
        window.on_pick_watch_folder(move || {
            let Some(path) = pick_folder_dialog() else {
                return;
            };
            let Some(win) = weak.upgrade() else {
                return;
            };
            let current = win.get_watch_folders_text().to_string();
            if current
                .lines()
                .any(|line| line.trim().eq_ignore_ascii_case(path.trim()))
            {
                return;
            }
            let mut next = current.trim_end().to_string();
            if !next.is_empty() {
                next.push('\n');
            }
            next.push_str(&path);
            win.set_watch_folders_text(SharedString::from(next));
        });
    }

    // 原生文件浏览按钮
    {
        let weak = weak.clone();
        window.on_browse_scrcpy_path(move || {
            if let Some(path) = pick_file_dialog("scrcpy") {
                if let Some(win) = weak.upgrade() {
                    win.set_scrcpy_exe_path(SharedString::from(path));
                }
            }
        });
    }
    {
        let weak = weak.clone();
        window.on_browse_adb_path(move || {
            if let Some(path) = pick_file_dialog("adb") {
                if let Some(win) = weak.upgrade() {
                    win.set_adb_path(SharedString::from(path));
                }
            }
        });
    }
    {
        let weak = weak.clone();
        window.on_browse_syncthing_path(move || {
            if let Some(path) = pick_file_dialog("syncthing") {
                if let Some(win) = weak.upgrade() {
                    win.set_syncthing_exe_path(SharedString::from(path));
                }
            }
        });
    }
    {
        let weak = weak.clone();
        window.on_browse_kde_cli_path(move || {
            if let Some(path) = pick_file_dialog("kdecli") {
                if let Some(win) = weak.upgrade() {
                    win.set_kdeconnect_cli_path(SharedString::from(path));
                }
            }
        });
    }

    // 设置页「从 ADB 刷新/选择」：后台线程读取 adb devices -l，不阻塞 UI
    {
        let aux = Rc::clone(aux);
        let weak = weak.clone();
        window.on_refresh_adb(move || {
            let Some(win) = weak.upgrade() else { return };
            trigger_adb_refresh(&win, &aux);
        });
    }
    {
        let aux = Rc::clone(aux);
        let weak = weak.clone();
        window.on_adb_device_picked(move |idx| {
            let serial = {
                let st = aux.borrow();
                st.adb_devices
                    .get(idx.max(0) as usize)
                    .map(|d| d.serial.clone())
            };
            if let (Some(serial), Some(win)) = (serial, weak.upgrade()) {
                win.set_primary_serial(SharedString::from(serial));
            }
        });
    }

    // 内置 KDE Connect：设备管理 / 配对请求 / 目标选择 / 重启 / 接收目录与日志
    {
        let service = Rc::clone(kde_builtin);
        let toasts = Rc::clone(toasts);
        window.on_kde_builtin_accept_pair(move |id| {
            let id = id.to_string();
            let result = {
                let guard = service.borrow();
                match guard.as_ref() {
                    Some(svc) => svc.accept_pairing(&id),
                    None => Err("内置 KDE Connect 未启用".to_string()),
                }
            };
            if let Err(err) = result {
                toasts.show_toned("接受配对失败", &err, "error", 3600, 2);
            }
        });
    }
    {
        let service = Rc::clone(kde_builtin);
        let toasts = Rc::clone(toasts);
        window.on_kde_builtin_reject_pair(move |id| {
            let id = id.to_string();
            let result = {
                let guard = service.borrow();
                match guard.as_ref() {
                    Some(svc) => svc.reject_pairing(&id),
                    None => Err("内置 KDE Connect 未启用".to_string()),
                }
            };
            if let Err(err) = result {
                toasts.show_toned("拒绝配对失败", &err, "error", 3600, 2);
            }
        });
    }
    {
        let service = Rc::clone(kde_builtin);
        let cfg_rc = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir_owned = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_kde_builtin_forget(move |id| {
            let id = id.to_string();
            let result = {
                let guard = service.borrow();
                match guard.as_ref() {
                    Some(svc) => svc.forget_device(&id),
                    None => Err("内置 KDE Connect 未启用".to_string()),
                }
            };
            match result {
                Ok(()) => {
                    if cfg_rc.borrow().kde_builtin_target_id.trim() == id.as_str() {
                        {
                            let mut c = cfg_rc.borrow_mut();
                            c.kde_builtin_target_id.clear();
                            let _ = c.save(&base_dir_owned);
                        }
                        if let Some(win) = weak.upgrade() {
                            win.set_kde_builtin_target_id(SharedString::from(""));
                        }
                    }
                }
                Err(err) => toasts.show_toned("取消配对失败", &err, "error", 3600, 2),
            }
        });
    }
    {
        let cfg_rc = Rc::clone(cfg);
        let base_dir_owned = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_kde_builtin_select_target(move |id| {
            let id = id.trim().to_string();
            if let Some(win) = weak.upgrade() {
                win.set_kde_builtin_target_id(SharedString::from(id.as_str()));
            }
            {
                let mut c = cfg_rc.borrow_mut();
                c.kde_builtin_target_id = id;
                let _ = c.save(&base_dir_owned);
            }
        });
    }
    {
        let service = Rc::clone(kde_builtin);
        let weak = weak.clone();
        let toasts = Rc::clone(toasts);
        window.on_kde_builtin_probe(move || {
            let Some(win) = weak.upgrade() else { return };
            let raw = win.get_kde_builtin_probe_ip().trim().to_string();
            if raw.is_empty() {
                toasts.show_toned(
                    "请输入手机 IP",
                    "例如 192.168.2.183 或 192.168.2.183:1716",
                    "通知",
                    3200,
                    0,
                );
                return;
            }
            let (ip_part, port) = match raw.split_once(':') {
                Some((ip, p)) => (ip, p.parse::<u16>().unwrap_or(1716)),
                None => (raw.as_str(), 1716),
            };
            let ip: std::net::IpAddr = match ip_part.parse() {
                Ok(ip) => ip,
                Err(_) => {
                    toasts.show_toned(
                        "IP 格式不正确",
                        "请输入类似 192.168.2.183 的局域网 IP",
                        "error",
                        3200,
                        2,
                    );
                    return;
                }
            };
            let result = {
                let guard = service.borrow();
                match guard.as_ref() {
                    Some(svc) => svc.probe_ip(ip, port),
                    None => Err("内置 KDE Connect 未启用，请先开启并点应用/保存".to_string()),
                }
            };
            match result {
                Ok(()) => toasts.show_toned(
                    "已发送探测包",
                    &format!("已向 {ip}:{port} 发送连接探测，请保持手机 KDE Connect 打开"),
                    "check",
                    3200,
                    1,
                ),
                Err(err) => toasts.show_toned("探测失败", &err, "error", 3600, 2),
            }
        });
    }
    {
        let service = Rc::clone(kde_builtin);
        let status = Rc::clone(kde_builtin_status);
        let cfg_rc = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir_owned = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_kde_builtin_restart(move || {
            let cfg_now = cfg_rc.borrow().clone();
            restart_kde_builtin_service(
                &service,
                &status,
                &cfg_now,
                &base_dir_owned,
                &toasts,
                kde_ipc_port,
            );
            if let Some(win) = weak.upgrade() {
                win.set_kde_builtin_status(SharedString::from(status.borrow().as_str()));
                sync_kde_builtin_ui(&win, service.borrow().as_ref(), &cfg_now, &base_dir_owned);
            }
        });
    }
    {
        let weak = weak.clone();
        window.on_browse_kde_receive_dir(move || {
            let Some(path) = pick_folder_dialog() else {
                return;
            };
            if let Some(win) = weak.upgrade() {
                win.set_kde_builtin_receive_dir(SharedString::from(path));
            }
        });
    }
    {
        let weak = weak.clone();
        let toasts = Rc::clone(toasts);
        let base_dir_owned = base_dir.to_path_buf();
        window.on_open_kde_receive_dir(move || {
            let dir = weak
                .upgrade()
                .map(|w| w.get_kde_builtin_receive_dir().trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| base_dir_owned.join("kde").join("received"));
            let _ = std::fs::create_dir_all(&dir);
            let dir_text = dir.to_string_lossy().to_string();
            if !open_path_with_default(&dir_text) {
                toasts.show_toned("打开接收目录失败", &dir_text, "error", 3600, 2);
            }
        });
    }
    {
        let toasts = Rc::clone(toasts);
        let base_dir_owned = base_dir.to_path_buf();
        window.on_open_kde_log(move || {
            let path = base_dir_owned.join("kde").join("kde.log");
            if !path.exists() {
                toasts.show_toned(
                    "暂无日志",
                    "启用内置 KDE Connect 后才会生成 kde.log",
                    "通知",
                    3200,
                    0,
                );
                return;
            }
            let path_text = path.to_string_lossy().to_string();
            if !open_path_with_default(&path_text) {
                toasts.show_toned("打开日志失败", &path_text, "error", 3600, 2);
            }
        });
    }

    // 系统通知权限 & 快捷方式 & KDE 快捷操作
    {
        let notif = Rc::clone(notif_handle);
        window.on_request_notif_access(move || {
            notif.request_access();
        });
    }
    window.on_open_notif_settings(move || {
        open_notification_settings();
    });
    {
        let weak = weak.clone();
        let toasts = Rc::clone(toasts);
        window.on_create_sendto_shortcut(move || {
            match send_to_phone::create_or_repair_sendto_shortcut() {
                Ok(msg) => {
                    toasts.show_toned("右键快捷方式已就绪", &msg, "check", 2600, 1);
                    if let Some(win) = weak.upgrade() {
                        let (ok, text) = send_to_phone::query_sendto_shortcut();
                        win.set_sendto_status_ok(ok);
                        win.set_sendto_status_text(SharedString::from(text));
                    }
                }
                Err(err) => {
                    toasts.show_toned("创建快捷方式失败", &err, "error", 4200, 2);
                }
            }
        });
    }
    {
        let toasts = Rc::clone(toasts);
        window.on_open_kde_connect(move || match send_to_phone::open_kde_connect() {
            Ok(()) => {}
            Err(err) => toasts.show_toned("打开 KDE Connect 失败", &err, "error", 3600, 2),
        });
    }

    {
        let weak = weak.clone();
        window.on_set_default_txt_editor(move || {
            let result = set_default_txt_editor();
            if let Some(win) = weak.upgrade() {
                match result {
                    Ok(()) => win.set_txt_association_status(SharedString::from(
                        "已注册，请在系统界面选择「MD3 Notify」作为 .txt 默认程序",
                    )),
                    Err(err) => win
                        .set_txt_association_status(SharedString::from(format!("设置失败：{err}"))),
                }
            }
        });
    }
    {
        let weak = weak.clone();
        window.on_open_txt_default_settings(move || {
            let result = open_txt_default_apps_settings();
            if let Some(win) = weak.upgrade() {
                match result {
                    Ok(()) => {
                        win.set_txt_association_status(SharedString::from(txt_association_status()))
                    }
                    Err(err) => win.set_txt_association_status(SharedString::from(format!(
                        "打开默认应用设置失败：{err}"
                    ))),
                }
            }
        });
    }

    // 通知卡片预览
    {
        let cfg = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_preview_notification(move || {
            let Some(win) = weak.upgrade() else { return };
            let snap = settings::read_config(&win, &cfg.borrow());
            preview_other_notification(&toasts, &base_dir, &snap);
        });
    }
    {
        let cfg = Rc::clone(cfg);
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_preview_send_progress(move || {
            let Some(win) = weak.upgrade() else { return };
            let snap = settings::read_config(&win, &cfg.borrow());
            preview_send_animation(&toasts, &base_dir, &snap);
        });
    }
    {
        let base_dir = base_dir.to_path_buf();
        let weak = weak.clone();
        window.on_preview_notify_sound(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let preset = settings::sound_mode_at(idx);
            if preset == "mute" {
                return;
            }
            let default_file = win.get_notif_sound_file().to_string();
            play_alert_preset(preset, &default_file, &base_dir);
        });
    }

    // ── Syncthing 独立设置页回调（所有 REST 调用均投递后台线程） ─────────────
    {
        let syncthing = Rc::clone(syncthing);
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        window.on_syncthing_service_start(move || {
            let Some(win) = weak.upgrade() else { return };
            if page.borrow().action_busy {
                return;
            }
            let already_running = page
                .borrow()
                .snapshot
                .as_ref()
                .map(|s| s.conn_state == syncthing_api::ServiceConnState::Running)
                .unwrap_or(false);
            if already_running {
                win.set_syncthing_status_message(SharedString::from("Syncthing 已在运行"));
                return;
            }
            sync_syncthing_manager_from_window(&mut syncthing.borrow_mut(), &win);
            match syncthing.borrow_mut().start() {
                Ok(()) => {
                    win.set_syncthing_service_status(SharedString::from("启动中…"));
                    win.set_syncthing_service_tone(0);
                    win.set_syncthing_status_message(SharedString::from(
                        "已拉起本地 syncthing.exe（--no-browser --no-console），等待 Web 接口就绪…",
                    ));
                    page.borrow_mut().next_refresh =
                        Some(Instant::now() + Duration::from_millis(650));
                    toasts.show_toned(
                        "Syncthing 正在启动",
                        "已静默拉起本地 syncthing.exe",
                        "Syncthing",
                        2000,
                        0,
                    );
                }
                Err(err) => {
                    toasts.show_toned("Syncthing 启动失败", &err, "error", 4600, 2);
                    win.set_syncthing_status_message(SharedString::from(err.as_str()));
                }
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_service_stop(move || {
            let Some(win) = weak.upgrade() else { return };
            if page.borrow().action_busy {
                return;
            }
            let input = syncthing_input_from_window(&win, &base_dir);
            win.set_syncthing_busy(true);
            win.set_syncthing_service_status(SharedString::from("停止中…"));
            win.set_syncthing_service_tone(0);
            win.set_syncthing_status_message(SharedString::from("正在请求 Syncthing 优雅退出…"));
            if !start_syncthing_service_shutdown(&page, input, false) {
                win.set_syncthing_busy(false);
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let syncthing = Rc::clone(syncthing);
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_service_restart(move || {
            let Some(win) = weak.upgrade() else { return };
            if page.borrow().action_busy {
                return;
            }
            sync_syncthing_manager_from_window(&mut syncthing.borrow_mut(), &win);
            let input = syncthing_input_from_window(&win, &base_dir);
            win.set_syncthing_busy(true);
            win.set_syncthing_service_status(SharedString::from("重启中…"));
            win.set_syncthing_service_tone(0);
            win.set_syncthing_status_message(SharedString::from("正在重启 Syncthing…"));
            if !start_syncthing_service_shutdown(&page, input, true) {
                win.set_syncthing_busy(false);
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_service_refresh(move || {
            let Some(win) = weak.upgrade() else { return };
            {
                let mut st = page.borrow_mut();
                if st.action_busy {
                    return;
                }
                st.seq = st.seq.wrapping_add(1);
                st.rx = None;
                st.next_refresh = Some(Instant::now());
            }
            win.set_syncthing_status_message(SharedString::from("正在刷新 Syncthing 状态…"));
            let input = syncthing_input_from_window(&win, &base_dir);
            start_syncthing_snapshot(&page, input);
        });
    }
    {
        let syncthing = Rc::clone(syncthing);
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        let toasts = Rc::clone(toasts);
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_open_web(move || {
            let Some(win) = weak.upgrade() else { return };
            let input = syncthing_input_from_window(&win, &base_dir);
            let endpoint = syncthing_api::resolve_endpoint(&input);
            let url = endpoint.base_url.clone();
            if syncthing_api::is_web_reachable(&url) {
                if let Err(err) = syncthing::open_web_console(&url) {
                    toasts.show_toned("打开 Syncthing 管理页失败", &err, "error", 3600, 2);
                }
                return;
            }
            sync_syncthing_manager_from_window(&mut syncthing.borrow_mut(), &win);
            match syncthing.borrow_mut().start() {
                Ok(()) => {
                    win.set_syncthing_service_status(SharedString::from("启动中…"));
                    win.set_syncthing_service_tone(0);
                    win.set_syncthing_status_message(SharedString::from(
                        "正在启动本地 syncthing.exe，Web 接口就绪后自动打开管理页…",
                    ));
                    page.borrow_mut().next_refresh =
                        Some(Instant::now() + Duration::from_millis(650));
                    let url_for_thread = url.clone();
                    let _ = std::thread::Builder::new()
                        .name("syncthing-open-web".to_string())
                        .spawn(move || {
                            let deadline = Instant::now() + Duration::from_millis(5000);
                            while Instant::now() < deadline {
                                if syncthing_api::is_web_reachable(&url_for_thread) {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(150));
                            }
                            let _ = syncthing::open_web_console(&url_for_thread);
                        });
                }
                Err(err) => {
                    toasts.show_toned("Syncthing 未运行", &err, "error", 4200, 2);
                    win.set_syncthing_status_message(SharedString::from(err.as_str()));
                }
            }
        });
    }
    {
        let self_copied = Rc::clone(self_copied);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        window.on_syncthing_copy_device_id(move || {
            let Some(win) = weak.upgrade() else { return };
            let id = win.get_syncthing_device_id().to_string();
            copy_history_text(&id, "已复制 Syncthing Device ID", &self_copied, &toasts);
        });
    }
    {
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        window.on_syncthing_show_qr(move || {
            let Some(win) = weak.upgrade() else { return };
            let id = win.get_syncthing_device_id().trim().to_string();
            if id.is_empty() {
                toasts.show(
                    "Syncthing",
                    "等待连接后显示本机 Device ID，再生成二维码",
                    "Syncthing",
                    2400,
                );
                return;
            }
            match syncthing_api::render_device_id_qr(&id) {
                Ok((w, h, rgba)) => {
                    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                        &rgba, w as u32, h as u32,
                    );
                    win.set_syncthing_qr_image(slint::Image::from_rgba8(buffer));
                    win.set_syncthing_qr_open(true);
                }
                Err(err) => toasts.show("Syncthing 二维码", &err, "Syncthing", 2600),
            }
        });
    }
    {
        let weak = weak.clone();
        window.on_browse_syncthing_home(move || {
            if let Some(path) = pick_folder_dialog() {
                if let Some(win) = weak.upgrade() {
                    win.set_syncthing_home_dir(SharedString::from(path));
                }
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        window.on_syncthing_folder_add(move || {
            let Some(win) = weak.upgrade() else { return };
            {
                let mut st = page.borrow_mut();
                st.folder_auto_id = true;
                st.share_choices = build_share_choices(st.snapshot.as_ref(), None);
                push_share_devices_model(&win, &st);
            }
            win.set_syncthing_folder_editing(false);
            win.set_syncthing_folder_edit_id(SharedString::from(""));
            win.set_syncthing_folder_form_title(SharedString::from("添加同步文件夹"));
            win.set_syncthing_folder_label(SharedString::from(""));
            win.set_syncthing_folder_id(SharedString::from(""));
            win.set_syncthing_folder_path(SharedString::from(""));
            win.set_syncthing_folder_type_index(0);
            win.set_syncthing_folder_fast_preset(true);
            win.set_syncthing_folder_ignore_delete(false);
            win.set_syncthing_folder_form_open(true);
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        window.on_syncthing_folder_cancel(move || {
            page.borrow_mut().folder_auto_id = false;
            if let Some(win) = weak.upgrade() {
                win.set_syncthing_folder_form_open(false);
            }
        });
    }
    {
        let weak = weak.clone();
        window.on_syncthing_folder_browse(move || {
            if let Some(path) = pick_folder_dialog() {
                if let Some(win) = weak.upgrade() {
                    win.set_syncthing_folder_path(SharedString::from(path));
                }
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        window.on_syncthing_folder_label_edited(move |label| {
            let Some(win) = weak.upgrade() else { return };
            let auto = page.borrow().folder_auto_id && !win.get_syncthing_folder_editing();
            if auto {
                let id = generate_folder_id(label.as_str());
                win.set_syncthing_folder_id(SharedString::from(id));
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        window.on_syncthing_folder_id_edited(move |id| {
            page.borrow_mut().folder_auto_id = id.trim().is_empty();
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        window.on_syncthing_share_toggled(move |idx, selected| {
            let Some(win) = weak.upgrade() else { return };
            let mut st = page.borrow_mut();
            if let Some(choice) = st.share_choices.get_mut(idx.max(0) as usize) {
                choice.selected = selected;
            }
            push_share_devices_model(&win, &st);
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_folder_save(move || {
            let Some(win) = weak.upgrade() else { return };
            let editing = win.get_syncthing_folder_editing();
            let original_id = win.get_syncthing_folder_edit_id().to_string();
            let id = win.get_syncthing_folder_id().to_string().trim().to_string();
            let label = win
                .get_syncthing_folder_label()
                .to_string()
                .trim()
                .to_string();
            let path = win
                .get_syncthing_folder_path()
                .to_string()
                .trim()
                .to_string();
            let type_index = win.get_syncthing_folder_type_index();
            let fast_preset = win.get_syncthing_folder_fast_preset();
            let ignore_delete = win.get_syncthing_folder_ignore_delete() && !fast_preset;
            if id.is_empty() {
                toasts.show(
                    "无法保存文件夹",
                    "Folder ID 不能为空；可填写显示名称自动生成",
                    "Syncthing",
                    2800,
                );
                return;
            }
            if path.is_empty() {
                toasts.show("无法保存文件夹", "请先选择本地同步路径", "Syncthing", 2800);
                return;
            }
            let device_ids: Vec<String> = {
                let st = page.borrow();
                st.share_choices
                    .iter()
                    .filter(|c| c.selected)
                    .map(|c| c.device_id.clone())
                    .collect()
            };
            let draft = syncthing_api::SyncthingFolderDraft {
                editing,
                original_id,
                id,
                label,
                path,
                folder_type: syncthing_api::folder_type_str(type_index).to_string(),
                device_ids,
                fast_preset,
                ignore_delete,
            };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::SaveFolder(draft),
                true,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from("正在保存文件夹配置…"));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_apply_fast_preset(move || {
            let Some(win) = weak.upgrade() else { return };
            let id = win
                .get_syncthing_folder_edit_id()
                .to_string()
                .trim()
                .to_string();
            if id.is_empty() {
                toasts.show("Syncthing", "请先编辑一个已有文件夹", "Syncthing", 2200);
                return;
            }
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::ApplyFastPreset(id),
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_folder_fast_preset(true);
                win.set_syncthing_folder_type_index(0);
                win.set_syncthing_folder_ignore_delete(false);
                win.set_syncthing_status_message(SharedString::from(
                    "正在应用极速双向同步预设（sendreceive · fsWatcherDelayS=1 · 无版本控制）…",
                ));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_folder_scan(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page
                .borrow()
                .snapshot
                .as_ref()
                .and_then(|s| s.folders.get(idx.max(0) as usize).map(|f| f.id.clone()));
            let Some(id) = target else { return };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::ScanFolder(id),
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from("正在触发文件夹重扫…"));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_folder_recover_marker(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page
                .borrow()
                .snapshot
                .as_ref()
                .and_then(|s| s.folders.get(idx.max(0) as usize).map(|f| f.id.clone()));
            let Some(id) = target else { return };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::RecoverFolderMarker { id },
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from(
                    "正在恢复 .stfolder 标记并触发重扫…",
                ));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_folder_pause(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page.borrow().snapshot.as_ref().and_then(|s| {
                s.folders
                    .get(idx.max(0) as usize)
                    .map(|f| (f.id.clone(), f.paused))
            });
            let Some((id, paused)) = target else { return };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::SetFolderPaused {
                    id,
                    paused: !paused,
                },
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from(if paused {
                    "正在恢复文件夹同步…"
                } else {
                    "正在暂停文件夹同步…"
                }));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        window.on_syncthing_folder_edit(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let folder = page
                .borrow()
                .snapshot
                .as_ref()
                .and_then(|s| s.folders.get(idx.max(0) as usize).cloned());
            let Some(folder) = folder else { return };
            {
                let mut st = page.borrow_mut();
                st.folder_auto_id = false;
                st.share_choices =
                    build_share_choices(st.snapshot.as_ref(), Some(&folder.device_ids));
                push_share_devices_model(&win, &st);
            }
            win.set_syncthing_folder_editing(true);
            win.set_syncthing_folder_edit_id(SharedString::from(folder.id.as_str()));
            win.set_syncthing_folder_form_title(SharedString::from(format!(
                "编辑同步文件夹 · {}",
                folder.label
            )));
            win.set_syncthing_folder_id(SharedString::from(folder.id.as_str()));
            win.set_syncthing_folder_label(SharedString::from(folder.label.as_str()));
            win.set_syncthing_folder_path(SharedString::from(folder.path.as_str()));
            win.set_syncthing_folder_type_index(folder.type_code);
            win.set_syncthing_folder_fast_preset(folder.preset_ok);
            win.set_syncthing_folder_ignore_delete(folder.ignore_delete);
            win.set_syncthing_folder_form_open(true);
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_confirm_accepted(move |kind, id| {
            let Some(win) = weak.upgrade() else { return };
            let id = id.to_string();
            if id.trim().is_empty() {
                return;
            }
            let cmd = if kind == 2 {
                syncthing_api::SyncthingCommand::RemoveDevice(id)
            } else {
                syncthing_api::SyncthingCommand::RemoveFolder(id)
            };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(&page, input, cmd, false) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from("正在更新 Syncthing 配置…"));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    window.on_syncthing_confirm_cancelled(move || {});
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_add_device(move || {
            let Some(win) = weak.upgrade() else { return };
            let device_id = win
                .get_syncthing_new_device_id()
                .to_string()
                .trim()
                .to_string();
            let name = win
                .get_syncthing_new_device_name()
                .to_string()
                .trim()
                .to_string();
            if device_id.is_empty() {
                toasts.show(
                    "无法添加设备",
                    "请填写 Syncthing Device ID",
                    "Syncthing",
                    2600,
                );
                return;
            }
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::AddDevice { device_id, name },
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_new_device_id(SharedString::from(""));
                win.set_syncthing_new_device_name(SharedString::from(""));
                win.set_syncthing_status_message(SharedString::from("正在添加已配对设备…"));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_pending_device_accept(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page
                .borrow()
                .snapshot
                .as_ref()
                .and_then(|s| s.pending_devices.get(idx.max(0) as usize).cloned());
            let Some(p) = target else { return };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::AcceptPendingDevice {
                    device_id: p.device_id,
                    name: p.name,
                    address: p.address,
                },
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from("正在接受设备配对请求…"));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_pending_device_ignore(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page.borrow().snapshot.as_ref().and_then(|s| {
                s.pending_devices
                    .get(idx.max(0) as usize)
                    .map(|p| p.device_id.clone())
            });
            let Some(id) = target else { return };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::IgnorePendingDevice(id),
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from("正在忽略待确认设备请求…"));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let weak = weak.clone();
        window.on_syncthing_pending_folder_path_edited(move |idx, path| {
            let key = page
                .borrow()
                .snapshot
                .as_ref()
                .and_then(|s| s.pending_folders.get(idx.max(0) as usize).map(|p| p.key()));
            let Some(key) = key else {
                let _ = weak.upgrade();
                return;
            };
            page.borrow_mut()
                .pending_paths
                .insert(key, path.to_string());
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let syncthing = Rc::clone(syncthing);
        let weak = weak.clone();
        window.on_syncthing_pending_folder_browse(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page
                .borrow()
                .snapshot
                .as_ref()
                .and_then(|s| s.pending_folders.get(idx.max(0) as usize).map(|p| p.key()));
            let Some(key) = target else { return };
            if let Some(path) = pick_folder_dialog() {
                {
                    let mut st = page.borrow_mut();
                    st.pending_paths.insert(key, path);
                }
                let running = syncthing.borrow_mut().is_running();
                let st = page.borrow();
                push_syncthing_snapshot(&win, &st, running, true);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_pending_folder_accept(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page
                .borrow()
                .snapshot
                .as_ref()
                .and_then(|s| s.pending_folders.get(idx.max(0) as usize).cloned());
            let Some(p) = target else { return };
            let key = p.key();
            let path = {
                let st = page.borrow();
                st.pending_paths
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| p.default_path.clone())
            };
            if path.trim().is_empty() {
                toasts.show(
                    "无法接受文件夹共享",
                    "请先为该文件夹选择本地保存路径",
                    "Syncthing",
                    3000,
                );
                return;
            }
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::AcceptPendingFolder {
                    device_id: p.device_id,
                    folder_id: p.folder_id,
                    label: p.label,
                    path,
                },
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from(
                    "正在接受文件夹共享请求并套用极速双向同步…",
                ));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }
    {
        let page = Rc::clone(syncthing_page);
        let toasts = Rc::clone(toasts);
        let weak = weak.clone();
        let base_dir = base_dir.to_path_buf();
        window.on_syncthing_pending_folder_ignore(move |idx| {
            let Some(win) = weak.upgrade() else { return };
            let target = page.borrow().snapshot.as_ref().and_then(|s| {
                s.pending_folders
                    .get(idx.max(0) as usize)
                    .map(|p| (p.device_id.clone(), p.folder_id.clone()))
            });
            let Some((device_id, folder_id)) = target else {
                return;
            };
            let input = syncthing_input_from_window(&win, &base_dir);
            if start_syncthing_action(
                &page,
                input,
                syncthing_api::SyncthingCommand::IgnorePendingFolder {
                    device_id,
                    folder_id,
                },
                false,
            ) {
                win.set_syncthing_busy(true);
                win.set_syncthing_status_message(SharedString::from("正在忽略待接收文件夹请求…"));
            } else {
                toasts.show("Syncthing", "已有操作正在进行，请稍候", "Syncthing", 1800);
            }
        });
    }

    // 原生标题栏关闭按钮：拦截并交由 poll_timer 销毁窗口
    {
        let close_flag = Rc::clone(close_flag);
        let weak = weak.clone();
        window.window().on_close_requested(move || {
            close_flag.set(true);
            if let Some(win) = weak.upgrade() {
                let _ = win.hide();
            }
            CloseRequestResponse::HideWindow
        });
    }

    center_settings_window(&window, &startup_cfg);
    if let Err(err) = window.show() {
        drop(guard);
        toasts.show_toned(
            "设置窗口打开失败",
            &format!("无法显示设置窗口：{err}"),
            "error",
            3600,
            2,
        );
        return;
    }
    center_settings_window(&window, &startup_cfg);
    theme::apply_dwm_round_corners(&window);
    theme::bring_window_to_front(&window);
    theme::apply_default_window_icon(&window);
    {
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_millis(120), move || {
            if let Some(win) = weak.upgrade() {
                theme::bring_window_to_front(&win);
                theme::apply_default_window_icon(&win);
            }
        });
    }
    *guard = Some(window);
}

/// 保存配置并热应用（历史窗口保持打开；热键 / 监听列表提示下次启动生效）。
#[allow(clippy::too_many_arguments)]
fn kde_send_port_path(base_dir: &Path) -> PathBuf {
    base_dir.join("kde_send.port")
}

fn start_kde_ipc_listener() -> Option<(u16, Receiver<Vec<String>>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let (tx, rx) = mpsc::channel::<Vec<String>>();
    std::thread::Builder::new()
        .name("kde-send-ipc".to_string())
        .spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    continue;
                };
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let Ok(read_clone) = stream.try_clone() else {
                        return;
                    };
                    let mut reader = BufReader::new(read_clone);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() {
                        return;
                    }
                    let Ok(value) = serde_json::from_str::<serde_json::Value>(line.trim()) else {
                        return;
                    };
                    let files: Vec<String> = value
                        .get("files")
                        .and_then(|f| f.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str())
                                .map(ToString::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    let ok = !files.is_empty() && tx.send(files).is_ok();
                    let mut out = stream;
                    let _ = writeln!(
                        out,
                        "{}",
                        if ok {
                            "{\"ok\":true}"
                        } else {
                            "{\"ok\":false}"
                        }
                    );
                    let _ = out.flush();
                });
            }
        })
        .ok()?;
    Some((port, rx))
}

fn try_send_files_via_ipc(base_dir: &Path, files: &[String]) -> bool {
    let Ok(port_text) = std::fs::read_to_string(kde_send_port_path(base_dir)) else {
        return false;
    };
    let Ok(port) = port_text.trim().parse::<u16>() else {
        return false;
    };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(800)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let request = serde_json::json!({ "cmd": "send", "files": files });
    let Ok(line) = serde_json::to_string(&request) else {
        return false;
    };
    if writeln!(stream, "{line}").is_err() || stream.flush().is_err() {
        return false;
    }
    let mut reader = BufReader::new(stream);
    let mut response = String::new();
    if reader.read_line(&mut response).is_err() {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(response.trim())
        .ok()
        .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}

fn sync_kde_builtin_ui(
    window: &SettingsWindow,
    service: Option<&KdeService>,
    cfg: &AppConfig,
    base_dir: &Path,
) {
    let target_id = cfg.kde_builtin_target_id.trim();
    let devices: Vec<KdeBuiltinDeviceItem> = service
        .map(|svc| {
            svc.paired_devices()
                .into_iter()
                .map(|(id, name, connected)| KdeBuiltinDeviceItem {
                    selected: !target_id.is_empty() && id == target_id,
                    status: SharedString::from(if connected {
                        "已连接"
                    } else {
                        "已配对，离线"
                    }),
                    id: SharedString::from(id),
                    name: SharedString::from(name),
                    connected,
                })
                .collect()
        })
        .unwrap_or_default();
    let pending: Vec<KdePendingPairItem> = service
        .map(|svc| {
            svc.pending_pairings()
                .into_iter()
                .map(|(id, name)| KdePendingPairItem {
                    id: SharedString::from(id),
                    name: SharedString::from(name),
                })
                .collect()
        })
        .unwrap_or_default();
    let effective = service
        .map(|svc| svc.receive_dir(&base_dir.join("kde")))
        .unwrap_or_else(|| {
            if cfg.kde_builtin_receive_dir.trim().is_empty() {
                base_dir.join("kde").join("received")
            } else {
                PathBuf::from(cfg.kde_builtin_receive_dir.trim())
            }
        });
    window.set_kde_builtin_devices(ModelRc::new(VecModel::from(devices)));
    window.set_kde_builtin_pending(ModelRc::new(VecModel::from(pending)));
    window.set_kde_builtin_receive_dir_effective(SharedString::from(
        effective.to_string_lossy().as_ref(),
    ));
}

fn restart_kde_builtin_service(
    service: &Rc<RefCell<Option<KdeService>>>,
    status: &Rc<RefCell<String>>,
    cfg: &AppConfig,
    base_dir: &Path,
    toasts: &Rc<ToastManager>,
    ipc_port: u16,
) {
    let port_path = kde_send_port_path(base_dir);
    // 先停旧服务（Drop 会置 running=false，后台线程 150~500ms 内退出并释放 1716 端口）
    if let Some(old) = service.borrow_mut().take() {
        drop(old);
    }
    let _ = std::fs::remove_file(&port_path);
    if !cfg.kde_builtin_enabled {
        *status.borrow_mut() = "未启用".to_string();
        return;
    }
    *status.borrow_mut() = "正在启动…".to_string();
    let device_name = if cfg.kde_builtin_device_name.trim().is_empty() {
        "MD3 Notify".to_string()
    } else {
        cfg.kde_builtin_device_name.trim().to_string()
    };
    let opts = ProbeOptions {
        data_dir: base_dir.join("kde"),
        device_name,
        auto_accept: cfg.kde_builtin_auto_accept,
        auto_pair: true,
        receive_dir: if cfg.kde_builtin_receive_dir.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(cfg.kde_builtin_receive_dir.trim()))
        },
        runcommand_enabled: cfg.kde_runcommand_enabled,
        runcommand_commands: cfg.kde_runcommand_commands.clone(),
    };
    match KdeService::start(opts) {
        Ok(svc) => {
            *status.borrow_mut() = svc.status_text();
            *service.borrow_mut() = Some(svc);
            if ipc_port != 0 {
                let _ = std::fs::write(&port_path, ipc_port.to_string());
            }
        }
        Err(err) => {
            let hint = if err.contains("绑定 UDP") || err.contains("绑定 TCP") {
                "（请确认已退出/卸载官方 KDE Connect，且没有其他 kde-probe 占用 1716 端口）"
            } else {
                ""
            };
            let msg = format!("{err}{hint}");
            *status.borrow_mut() = format!("启动失败：{msg}");
            toasts.show_toned("内置 KDE Connect 启动失败", &msg, "error", 5200, 2);
        }
    }
}

fn handle_kde_ipc_send(
    files: Vec<String>,
    service: &Rc<RefCell<Option<KdeService>>>,
    cfg: &Rc<RefCell<AppConfig>>,
    toasts: &Rc<ToastManager>,
) {
    let guard = service.borrow();
    let Some(svc) = guard.as_ref() else {
        toasts.show_toned(
            "内置 KDE Connect 未启用",
            "请在 设置 → KDE Connect 开启内置服务后再使用发送到手机",
            "error",
            3600,
            2,
        );
        return;
    };
    if !svc.has_connection() {
        toasts.show_toned(
            "手机未连接",
            "请在手机打开 KDE Connect，确认已配对并连接后再发送",
            "error",
            3600,
            2,
        );
        return;
    }
    let cfg_now = cfg.borrow().clone();
    let target_id = cfg_now.kde_builtin_target_id.trim();
    let target_opt = if target_id.is_empty() {
        None
    } else {
        Some(target_id)
    };
    let label = svc
        .paired_devices()
        .into_iter()
        .find(|(id, _, _)| target_opt.map(|t| t == id).unwrap_or(true))
        .map(|(_, name, _)| name)
        .unwrap_or_else(|| "手机".to_string());
    let summary = send_to_phone::send_file_summary(&files)
        .map(|(body, _)| body)
        .unwrap_or_else(|_| format!("共 {} 个文件", files.len()));
    if cfg_now.send_notify_enabled && cfg_now.send_show_progress_card {
        toasts.show_keyed(
            &format!("正在发送到 {label}…"),
            &summary,
            "send",
            0,
            0,
            "kde_builtin_send",
            cfg_now.send_pin_progress_bottom,
            true,
            true,
        );
    }
    for file in &files {
        if let Err(err) = svc.send_file_to(target_opt, Path::new(file)) {
            if cfg_now.send_notify_enabled {
                toasts.finish_by_key(
                    "kde_builtin_send",
                    "发送到手机失败",
                    &format!(
                        "{}：{err}",
                        Path::new(file)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or(file)
                    ),
                    "error",
                    2,
                    cfg_now.send_failure_ms.max(800),
                );
            }
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pump_kde_builtin_events(
    service: &KdeService,
    cfg: &Rc<RefCell<AppConfig>>,
    base_dir: &Path,
    toasts: &Rc<ToastManager>,
    history: &Rc<RefCell<HistoryStore>>,
    history_window: &Rc<RefCell<Option<HistoryWindow>>>,
    history_view: &Rc<RefCell<HistoryViewState>>,
    self_copied: &Rc<RefCell<Option<String>>>,
) {
    while let Some(ev) = service.try_recv_event() {
        match ev {
            KdeEvent::Status(msg) => {
                toasts.show_toned("KDE Connect", &msg, "check", 2400, 0);
            }
            KdeEvent::Notification {
                device_id,
                app_name,
                title,
                text,
                id,
                actions,
                request_reply_id,
            } => {
                let preview = preview_text(&text, 2000);
                let full_text = if text.trim().is_empty() {
                    title.clone()
                } else {
                    text.clone()
                };
                let source = if app_name.trim().is_empty() {
                    "KDE Connect".to_string()
                } else {
                    format!("KDE Connect · {}", app_name.trim())
                };
                let (sound_enabled, sound_preset, sound_file, display_ms) = {
                    let cfg_now = cfg.borrow();
                    let rule = cfg_now.resolve_app_source_notify_rule("KDE Connect");
                    (
                        rule.sound_enabled && !cfg_now.mute_notification_sounds,
                        rule.sound_preset_id().to_string(),
                        cfg_now.notif_sound_file.clone(),
                        rule.display_ms.max(300),
                    )
                };
                history
                    .borrow_mut()
                    .push_with("notif", &source, &title, &preview, &full_text, None);
                refresh_open_history(history_window, history, history_view);
                if sound_enabled {
                    play_alert_preset(&sound_preset, &sound_file, base_dir);
                }
                let body = if preview.is_empty() {
                    &source
                } else {
                    &preview
                };
                let key = format!("kde_notif_{}_{}", device_id, id);
                toasts.show_with(
                    &title,
                    body,
                    "bell",
                    display_ms,
                    0,
                    ToastOptions {
                        replace_key: Some(key),
                        payload: ToastPayload {
                            kind: "notif".to_string(),
                            target_path: None,
                            full_text: Some(full_text),
                            source: source.clone(),
                            device_id: Some(device_id),
                            notification_id: Some(id),
                            request_reply_id,
                            actions,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                );
            }
            KdeEvent::NotificationCancel { device_id, id } => {
                toasts.dismiss_by_key(&format!("kde_notif_{}_{}", device_id, id));
            }
            KdeEvent::Share {
                device_id: _,
                text,
                url,
            } => {
                let display_ms = cfg
                    .borrow()
                    .resolve_app_source_notify_rule("KDE Connect")
                    .display_ms
                    .max(3000);
                if !url.trim().is_empty() {
                    let url_trim = url.trim().to_string();
                    let preview_url = preview_text(&url_trim, 220);
                    let body = if text.trim().is_empty() {
                        preview_url.clone()
                    } else {
                        format!("{} · {}", preview_text(&text, 120), preview_url)
                    };
                    history.borrow_mut().push_with(
                        "link",
                        "KDE Connect · 手机分享",
                        "收到手机链接",
                        &body,
                        &url_trim,
                        Some(url_trim.clone()),
                    );
                    refresh_open_history(history_window, history, history_view);
                    toasts.show_actionable(
                        "收到手机链接",
                        &body,
                        "通知",
                        display_ms,
                        ToastPayload {
                            kind: "link".to_string(),
                            target_path: Some(url_trim.clone()),
                            full_text: Some(url_trim),
                            source: "KDE Connect · 手机分享".to_string(),
                            ..Default::default()
                        },
                    );
                } else if !text.trim().is_empty() {
                    let preview = preview_text(&text, 220);
                    history.borrow_mut().push_with(
                        "clip",
                        "KDE Connect · 手机分享",
                        "收到手机分享的文字",
                        &preview,
                        &text,
                        None,
                    );
                    refresh_open_history(history_window, history, history_view);
                    toasts.show_actionable(
                        "收到手机分享的文字",
                        &preview,
                        "剪贴板",
                        display_ms,
                        ToastPayload {
                            kind: "clip".to_string(),
                            target_path: None,
                            full_text: Some(text),
                            source: "KDE Connect · 手机分享".to_string(),
                            ..Default::default()
                        },
                    );
                }
            }
            KdeEvent::Clipboard { content, connect } => {
                if content.is_empty() {
                    continue;
                }
                *self_copied.borrow_mut() = Some(content.clone());
                if let Err(err) = clipboard_watch::set_clipboard_text(&content) {
                    *self_copied.borrow_mut() = None;
                    toasts.show_toned("同步手机剪贴板失败", &err, "error", 3600, 2);
                    continue;
                }
                if connect {
                    continue;
                }
                let (preview, sound_enabled, sound_preset, sound_file, display_ms, paused) = {
                    let cfg_now = cfg.borrow();
                    (
                        preview_text(&content, 120),
                        cfg_now.clip_sound_enabled && !cfg_now.mute_notification_sounds,
                        cfg_now.clip_sound_preset_id(),
                        cfg_now.notif_sound_file.clone(),
                        cfg_now.clip_display_ms,
                        cfg_now.pause_clipboard_notifications,
                    )
                };
                if paused {
                    continue;
                }
                history.borrow_mut().push_with(
                    "clip",
                    "剪贴板",
                    "剪贴板已更新",
                    &preview,
                    &content,
                    None,
                );
                refresh_open_history(history_window, history, history_view);
                if sound_enabled {
                    play_alert_preset(&sound_preset, &sound_file, base_dir);
                }
                toasts.show_actionable(
                    "剪贴板已更新",
                    &preview,
                    "剪贴板",
                    display_ms,
                    ToastPayload {
                        kind: "clip".to_string(),
                        target_path: None,
                        full_text: Some(content),
                        source: "剪贴板".to_string(),
                        ..Default::default()
                    },
                );
            }
            KdeEvent::FileReceived { filename, path } => {
                let parent = path
                    .parent()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                let (sound_enabled, sound_preset, sound_file, display_ms) = {
                    let cfg_now = cfg.borrow();
                    let rule = cfg_now.folder_source_notify_rule();
                    (
                        rule.sound_enabled && !cfg_now.mute_notification_sounds,
                        rule.sound_preset_id().to_string(),
                        cfg_now.notif_sound_file.clone(),
                        rule.display_ms.max(300),
                    )
                };
                let title = format!("收到手机文件：{filename}");
                let path_string = path.to_string_lossy().to_string();
                history.borrow_mut().push_with(
                    "folder",
                    "KDE Connect",
                    &title,
                    &parent,
                    &parent,
                    Some(path_string.clone()),
                );
                refresh_open_history(history_window, history, history_view);
                if sound_enabled {
                    play_alert_preset(&sound_preset, &sound_file, base_dir);
                }
                toasts.show_actionable(
                    &title,
                    &parent,
                    "文件",
                    display_ms,
                    ToastPayload {
                        kind: "folder".to_string(),
                        target_path: Some(path_string),
                        full_text: None,
                        source: "KDE Connect".to_string(),
                        ..Default::default()
                    },
                );
            }
            KdeEvent::FileSendProgress {
                filename,
                sent,
                total,
            } => {
                let cfg_now = cfg.borrow();
                if !cfg_now.send_notify_enabled || !cfg_now.send_show_progress_card {
                    continue;
                }
                let label = if cfg_now.device_label.trim().is_empty() {
                    "手机".to_string()
                } else {
                    cfg_now.device_label.trim().to_string()
                };
                let pct = if total > 0 {
                    ((sent.min(total) * 100) / total) as u32
                } else {
                    100
                };
                toasts.update_loading_by_key(
                    "kde_builtin_send",
                    &format!("正在发送到 {label}… {pct}%"),
                    &filename,
                );
            }
            KdeEvent::FileSendResult {
                filename,
                path: _,
                result,
            } => {
                let cfg_now = cfg.borrow().clone();
                if !cfg_now.send_notify_enabled {
                    continue;
                }
                let label = if cfg_now.device_label.trim().is_empty() {
                    "手机".to_string()
                } else {
                    cfg_now.device_label.trim().to_string()
                };
                match result {
                    Ok(()) => {
                        toasts.finish_by_key(
                            "kde_builtin_send",
                            &format!("已发送到 {label}"),
                            &filename,
                            "check",
                            1,
                            cfg_now.send_success_ms.max(800),
                        );
                        let sound_preset = cfg_now.send_sound_preset_id();
                        if sound_preset != "mute" && !cfg_now.mute_notification_sounds {
                            play_alert_preset(&sound_preset, &cfg_now.notif_sound_file, base_dir);
                        }
                    }
                    Err(err) => {
                        toasts.finish_by_key(
                            "kde_builtin_send",
                            "发送到手机失败",
                            &format!("{filename}：{err}"),
                            "error",
                            2,
                            cfg_now.send_failure_ms.max(800),
                        );
                    }
                }
            }
            KdeEvent::PairingRequest {
                device_id: _,
                device_name,
            } => {
                toasts.show_toned(
                    "手机请求配对",
                    &format!(
                        "{device_name} 请求配对：请到 设置 → KDE Connect →「配对与设备」点接受，或开启「自动接受手机发起的配对」"
                    ),
                    "通知",
                    4600,
                    1,
                );
            }
            KdeEvent::Connected {
                device_id: _,
                device_name,
                paired,
            } => {
                let _ = (device_name, paired);
            }
            KdeEvent::Disconnected { device_id: _ } => {}
        }
    }
}

fn apply_settings_change(
    window: &SettingsWindow,
    base_dir: &Path,
    cfg: &Rc<RefCell<AppConfig>>,
    history: &Rc<RefCell<HistoryStore>>,
    toasts: &Rc<ToastManager>,
    syncthing: &Rc<RefCell<SyncthingManager>>,
    history_window: &Rc<RefCell<Option<HistoryWindow>>>,
    history_view: &Rc<RefCell<HistoryViewState>>,
    watcher: &mut Option<FolderWatchHandle>,
    notif_handle: &NotifWatchHandle,
) -> Result<AppConfig, String> {
    let mut new_cfg = {
        let base = cfg.borrow();
        settings::read_config(window, &base)
    };
    // 开机自启（HKCU Run）与配置同步：仅在勾选状态变化时写注册表
    let want_autostart = window.get_autostart_enabled();
    if want_autostart != tray::autostart_enabled() {
        tray::set_autostart(want_autostart)?;
    }
    new_cfg.autostart = want_autostart;
    new_cfg
        .save(base_dir)
        .map_err(|e| format!("写入 md3_config.json 失败：{e}"))?;

    history
        .borrow_mut()
        .set_max_items(new_cfg.history_max_items);
    toasts.update_settings(settings::toast_settings_from_config(&new_cfg));
    syncthing.borrow_mut().set_options(
        new_cfg.syncthing_exe_path.clone(),
        new_cfg.syncthing_home_dir.clone(),
        new_cfg.syncthing_web_url.clone(),
        new_cfg.syncthing_api_key.clone(),
    );
    // WinRT 监听应用列表即时生效
    notif_handle.set_watched_apps(new_cfg.watched_apps.clone());
    // 文件夹监控热更新：开关/包含子目录/监控目录保存后立即重建 watcher
    rebuild_folder_watcher(watcher, &new_cfg);
    *cfg.borrow_mut() = new_cfg.clone();
    settings::apply_runtime_status(
        window,
        &new_cfg,
        &notif_handle.status_text(),
        notif_handle.status_code(),
    );
    refresh_open_history(history_window, history, history_view);
    Ok(new_cfg)
}

fn capture_scrcpy_positions(
    scrcpy_ctrl: &mut ScrcpyController,
    cfg: &Rc<RefCell<AppConfig>>,
    base_dir: &Path,
) {
    let changed = scrcpy_ctrl.capture_window_positions();
    if changed.is_empty() {
        return;
    }
    let mut cfg_now = cfg.borrow_mut();
    let mut dirty = false;
    for (key, x, y) in changed {
        let pos = config::ScrcpyWindowPosition { x, y };
        if cfg_now.scrcpy_window_positions.get(&key) != Some(&pos) {
            cfg_now.scrcpy_window_positions.insert(key, pos);
            dirty = true;
        }
    }
    if dirty {
        let _ = cfg_now.save(base_dir);
    }
}

fn apply_scrcpy_toggle(
    scrcpy_ctrl: &mut ScrcpyController,
    app_tray: &mut tray::AppTray,
    toasts: &ToastManager,
    base_dir: &Path,
    cfg: &AppConfig,
) {
    let outcome = scrcpy_ctrl.toggle(base_dir, cfg);
    app_tray.set_scrcpy_state(scrcpy_ctrl.tray_state());
    match outcome {
        ToggleOutcome::Hidden => toasts.show_keyed(
            "投屏已隐藏",
            "不断开投屏 · 热键或托盘可秒显",
            "cast",
            1300,
            0,
            "scrcpy_state",
            false,
            false,
            false,
        ),
        ToggleOutcome::Shown => toasts.show_keyed(
            "投屏已显示",
            "已恢复到前台",
            "cast",
            1100,
            0,
            "scrcpy_state",
            false,
            false,
            false,
        ),
        ToggleOutcome::Launching(exe) => {
            let body = if exe.is_empty() {
                "scrcpy.exe 正在启动，请稍候…".to_string()
            } else {
                format!("已启动 {exe}，请稍候…")
            };
            toasts.show_keyed(
                "正在启动投屏",
                &body,
                "cast",
                1800,
                0,
                "scrcpy_state",
                false,
                false,
                false,
            );
        }
        ToggleOutcome::LaunchFailed(err) => {
            toasts.show_keyed(
                "启动投屏失败",
                &err,
                "error",
                3800,
                2,
                "scrcpy_state",
                false,
                false,
                false,
            );
        }
        ToggleOutcome::NotFound => {
            toasts.show_keyed(
                "未找到 scrcpy.exe",
                "请在设置「投屏」中指定 scrcpy.exe 路径，或将 scrcpy-win64 解压到程序目录的 scrcpy\\scrcpy.exe",
                "error",
                3600,
                2,
                "scrcpy_state",
                false,
                false,
                false,
            );
        }
    }
}

fn apply_scrcpy_serial(
    scrcpy_ctrl: &mut ScrcpyController,
    app_tray: &mut tray::AppTray,
    toasts: &ToastManager,
    base_dir: &Path,
    cfg: &AppConfig,
    serial: &str,
) {
    // 按 serial 维护多实例：启动新设备不会关闭其他 serial；同一设备已运行则仅恢复/置顶
    let outcome = scrcpy_ctrl.launch_serial(base_dir, cfg, serial);
    app_tray.set_scrcpy_state(scrcpy_ctrl.tray_state());
    match outcome {
        ToggleOutcome::Launching(_exe) => {
            toasts.show_keyed(
                "正在启动投屏",
                &format!("正在连接指定设备 {serial}…"),
                "cast",
                1800,
                0,
                "scrcpy_state",
                false,
                false,
                false,
            );
        }
        ToggleOutcome::Shown => {
            toasts.show_keyed(
                "投屏已显示",
                &format!("已恢复并置顶 {serial}"),
                "cast",
                1300,
                0,
                "scrcpy_state",
                false,
                false,
                false,
            );
        }
        ToggleOutcome::Hidden => {}
        ToggleOutcome::LaunchFailed(err) => {
            toasts.show_keyed(
                "启动投屏失败",
                &err,
                "error",
                4200,
                2,
                "scrcpy_state",
                false,
                false,
                false,
            );
        }
        ToggleOutcome::NotFound => {
            toasts.show_keyed(
                "未找到 scrcpy.exe",
                "请在设置「投屏」中指定 scrcpy.exe 路径，或将 scrcpy-win64 解压到程序目录的 scrcpy\\scrcpy.exe",
                "error",
                3600,
                2,
                "scrcpy_state",
                false,
                false,
                false,
            );
        }
    }
}

#[cfg(windows)]
fn play_alert_sound(sound_file: &str, base_dir: &std::path::Path) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_OK;
    use windows::core::HSTRING;

    let trimmed = sound_file.trim();
    if !trimmed.is_empty() {
        let path = std::path::Path::new(trimmed);
        let full = if path.is_absolute() {
            path.to_path_buf()
        } else {
            base_dir.join(path)
        };
        if full.is_file() {
            let wide = HSTRING::from(full.as_os_str().to_string_lossy().as_ref());
            let ok = unsafe { PlaySoundW(&wide, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
            if ok.as_bool() {
                return;
            }
        }
    }
    let _ = unsafe { MessageBeep(MB_OK) };
}

#[cfg(windows)]
fn play_windows_media_or_beep(
    file_name: &str,
    fallback_beep: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE,
) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::core::HSTRING;

    let media_dir = std::env::var_os("WINDIR")
        .or_else(|| std::env::var_os("SystemRoot"))
        .map(std::path::PathBuf::from)
        .map(|p| p.join("Media"));
    if let Some(dir) = media_dir {
        let path = dir.join(file_name);
        if path.is_file() {
            let wide = HSTRING::from(path.as_os_str().to_string_lossy().as_ref());
            let ok = unsafe { PlaySoundW(&wide, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
            if ok.as_bool() {
                return;
            }
        }
    }
    let _ = unsafe { MessageBeep(fallback_beep) };
}

/// 内嵌单/双音节提示音 WAV（避免安装包额外释放文件；SND_MEMORY + SND_ASYNC 直接播放静态字节）。
const TONE_DING_WAV: &[u8] = include_bytes!("../assets/sounds/tone_ding.wav");
const TONE_DONG_WAV: &[u8] = include_bytes!("../assets/sounds/tone_dong.wav");
const TONE_DI_WAV: &[u8] = include_bytes!("../assets/sounds/tone_di.wav");
const TONE_DA_WAV: &[u8] = include_bytes!("../assets/sounds/tone_da.wav");
const TONE_DU_WAV: &[u8] = include_bytes!("../assets/sounds/tone_du.wav");
const TONE_BO_WAV: &[u8] = include_bytes!("../assets/sounds/tone_bo.wav");
const TONE_LING_WAV: &[u8] = include_bytes!("../assets/sounds/tone_ling.wav");
const TONE_JING_WAV: &[u8] = include_bytes!("../assets/sounds/tone_jing.wav");
const TONE_MU_WAV: &[u8] = include_bytes!("../assets/sounds/tone_mu.wav");
const TONE_YUN_WAV: &[u8] = include_bytes!("../assets/sounds/tone_yun.wav");
const TONE_CLEAR_WAV: &[u8] = include_bytes!("../assets/sounds/tone_clear.wav");
const TONE_SOFT_WAV: &[u8] = include_bytes!("../assets/sounds/tone_soft.wav");
const TONE_BRIGHT_WAV: &[u8] = include_bytes!("../assets/sounds/tone_bright.wav");
const TONE_CALM_WAV: &[u8] = include_bytes!("../assets/sounds/tone_calm.wav");
const TONE_WATER_WAV: &[u8] = include_bytes!("../assets/sounds/tone_water.wav");
const TONE_STAR_WAV: &[u8] = include_bytes!("../assets/sounds/tone_star.wav");

#[cfg(windows)]
fn play_embedded_tone_or_beep(
    wav: &'static [u8],
    fallback_beep: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE,
) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::core::PCWSTR;
    let ptr = PCWSTR(wav.as_ptr() as *const u16);
    let ok = unsafe { PlaySoundW(ptr, None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    if !ok.as_bool() {
        let _ = unsafe { MessageBeep(fallback_beep) };
    }
}

/// 按分来源音效预设播放：default=默认提示音文件；mute=静音；其余使用 Windows 内置 Media 音效、
/// 内嵌单/双音节提示音（带自然尾音），缺失时回退系统蜂鸣。
#[cfg(windows)]
fn play_alert_preset(preset: &str, default_file: &str, base_dir: &std::path::Path) {
    use windows::Win32::UI::WindowsAndMessaging::{
        MB_ICONASTERISK, MB_ICONEXCLAMATION, MB_ICONHAND, MB_OK,
    };
    match preset {
        "mute" => {}
        "system_notify" => {
            play_windows_media_or_beep("Windows Notify System Generic.wav", MB_ICONASTERISK)
        }
        "system_message" => {
            play_windows_media_or_beep("Windows Notify Messaging.wav", MB_ICONASTERISK)
        }
        "system_email" => play_windows_media_or_beep("Windows Notify Email.wav", MB_ICONASTERISK),
        "chime" => play_windows_media_or_beep("chimes.wav", MB_OK),
        "warning" => play_windows_media_or_beep("Windows Exclamation.wav", MB_ICONEXCLAMATION),
        "error" => play_windows_media_or_beep("Windows Critical Stop.wav", MB_ICONHAND),
        "tone_ding" => play_embedded_tone_or_beep(TONE_DING_WAV, MB_ICONASTERISK),
        "tone_dong" => play_embedded_tone_or_beep(TONE_DONG_WAV, MB_OK),
        "tone_di" => play_embedded_tone_or_beep(TONE_DI_WAV, MB_ICONASTERISK),
        "tone_da" => play_embedded_tone_or_beep(TONE_DA_WAV, MB_OK),
        "tone_du" => play_embedded_tone_or_beep(TONE_DU_WAV, MB_OK),
        "tone_bo" => play_embedded_tone_or_beep(TONE_BO_WAV, MB_ICONASTERISK),
        "tone_ling" => play_embedded_tone_or_beep(TONE_LING_WAV, MB_ICONASTERISK),
        "tone_jing" => play_embedded_tone_or_beep(TONE_JING_WAV, MB_ICONASTERISK),
        "tone_mu" => play_embedded_tone_or_beep(TONE_MU_WAV, MB_OK),
        "tone_yun" => play_embedded_tone_or_beep(TONE_YUN_WAV, MB_OK),
        "tone_clear" => play_embedded_tone_or_beep(TONE_CLEAR_WAV, MB_ICONASTERISK),
        "tone_soft" => play_embedded_tone_or_beep(TONE_SOFT_WAV, MB_OK),
        "tone_bright" => play_embedded_tone_or_beep(TONE_BRIGHT_WAV, MB_ICONASTERISK),
        "tone_calm" => play_embedded_tone_or_beep(TONE_CALM_WAV, MB_OK),
        "tone_water" => play_embedded_tone_or_beep(TONE_WATER_WAV, MB_ICONASTERISK),
        "tone_star" => play_embedded_tone_or_beep(TONE_STAR_WAV, MB_ICONASTERISK),
        _ => play_alert_sound(default_file, base_dir),
    }
}

#[cfg(not(windows))]
fn play_alert_preset(_preset: &str, _default_file: &str, _base_dir: &std::path::Path) {}

// ───────────────────────── 通知 / 发送动画预览（托盘与设置页统一） ─────────────────────────

fn preview_other_notification(toasts: &Rc<ToastManager>, base_dir: &Path, cfg: &AppConfig) {
    let rule = cfg.default_source_notify_rule();
    if rule.sound_enabled && !cfg.mute_notification_sounds {
        play_alert_preset(rule.sound_preset_id(), &cfg.notif_sound_file, base_dir);
    }
    toasts.show(
        "预览普通通知",
        "这是一条示例通知卡片，用于验证样式、堆叠与提示音",
        "通知",
        cfg.notif_display_ms.max(1200),
    );
}

fn preview_send_animation(toasts: &Rc<ToastManager>, base_dir: &Path, cfg: &AppConfig) {
    static PREVIEW_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = PREVIEW_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let label = if cfg.device_label.trim().is_empty() {
        "手机".to_string()
    } else {
        cfg.device_label.trim().to_string()
    };
    let key = format!("kde_send_preview_{seq}");
    let body = "示例文件.png (2.4 MB)";
    if cfg.send_show_progress_card {
        toasts.show_keyed(
            &format!("正在发送到 {label}…"),
            body,
            "send",
            0,
            0,
            &key,
            cfg.send_pin_progress_bottom,
            true,
            true,
        );
    }
    let toasts2 = Rc::clone(toasts);
    let base2 = base_dir.to_path_buf();
    let success = cfg.send_success_ms.max(800);
    let send_sound_preset = cfg.send_sound_preset_id();
    let sound_enabled = send_sound_preset != "mute" && !cfg.mute_notification_sounds;
    let sound_file = cfg.notif_sound_file.clone();
    Timer::single_shot(Duration::from_millis(1800), move || {
        toasts2.finish_by_key(
            &key,
            &format!("已提交到 {label}"),
            body,
            "check",
            1,
            success,
        );
        if sound_enabled {
            play_alert_preset(&send_sound_preset, &sound_file, &base2);
        }
    });
}

// ───────────────────────── 发送到手机 CLI 模式 ─────────────────────────

fn parse_send_mode_args(args: &[String]) -> Option<Vec<String>> {
    let first = args.first()?;
    let mut files: Vec<String> = Vec::new();
    if first == "--send" {
        files.extend(args[1..].iter().cloned());
    } else if let Some(rest) = first.strip_prefix("--send=") {
        if !rest.trim().is_empty() {
            files.push(rest.to_string());
        }
        files.extend(args[1..].iter().cloned());
    } else {
        return None;
    }
    Some(files.into_iter().filter(|f| !f.trim().is_empty()).collect())
}

fn send_key_for(files: &[String], device_id: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    files.join("\n").hash(&mut hasher);
    device_id.trim().to_lowercase().hash(&mut hasher);
    format!("kde_send_{:016x}", hasher.finish())
}

fn run_send_cli_mode(
    base_dir: &Path,
    cfg: AppConfig,
    files: Vec<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    // 运行中的 MD3 Notify 若已启用内置 KDE Connect，则通过本机回环 IPC 交给主进程发送，
    // 不再依赖官方 kdeconnect-cli。
    if try_send_files_via_ipc(base_dir, &files) {
        return Ok(());
    }
    if !cfg.send_notify_enabled {
        // 文件传送通知关闭：静默发送，不创建 Toast 窗口与事件循环
        return match send_to_phone::send_files_with(
            &files,
            &cfg.device_id,
            &cfg.device_label,
            &cfg.kdeconnect_cli_path,
        ) {
            Ok(report) => {
                if let Some((id, name)) = report.auto_device {
                    let mut updated = AppConfig::load_or_default(base_dir);
                    updated.device_id = id;
                    updated.device_label = name;
                    let _ = updated.save(base_dir);
                }
                Ok(())
            }
            Err(err) => Err(err.into()),
        };
    }
    let toasts = Rc::new(ToastManager::new(settings::toast_settings_from_config(
        &cfg,
    )));
    let label = if cfg.device_label.trim().is_empty() {
        "手机".to_string()
    } else {
        cfg.device_label.trim().to_string()
    };
    let summary = match send_to_phone::send_file_summary(&files) {
        Ok((body, _total)) => body,
        Err(err) => {
            let hold = cfg.send_failure_ms.max(1200) + 300;
            let toasts_err = Rc::clone(&toasts);
            let err_msg = err.clone();
            // 延迟到事件循环启动后再创建窗口，避免 winit 后端尚未初始化导致窗口创建失败无提示
            Timer::single_shot(Duration::from_millis(30), move || {
                toasts_err.show_toned(
                    "发送到手机失败",
                    &err_msg,
                    "error",
                    hold.saturating_sub(300),
                    2,
                );
                Timer::single_shot(Duration::from_millis(hold), || {
                    let _ = slint::quit_event_loop();
                });
            });
            let _ = slint::run_event_loop_until_quit();
            return Ok(());
        }
    };
    let key = send_key_for(&files, &cfg.device_id);
    let (tx, rx) = mpsc::channel::<Result<send_to_phone::SendReport, String>>();
    let state = Rc::new(Cell::new(false));
    let poll = Rc::new(Timer::default());
    let toasts_poll = Rc::clone(&toasts);
    let poll_inner = Rc::clone(&poll);
    let state_poll = Rc::clone(&state);
    let base_dir = base_dir.to_path_buf();
    let success_ms = cfg.send_success_ms.max(800);
    let failure_ms = cfg.send_failure_ms.max(800);
    let send_sound_preset = cfg.send_sound_preset_id();
    let sound_enabled = send_sound_preset != "mute" && !cfg.mute_notification_sounds;
    let sound_file = cfg.notif_sound_file.clone();
    let label_poll = label.clone();
    let key_poll = key.clone();
    let base_poll = base_dir.clone();
    let files_spawn = files.clone();
    let cfg_spawn = cfg.clone();
    let summary_poll = summary.clone();
    poll.start(TimerMode::Repeated, Duration::from_millis(30), move || {
        if !state_poll.replace(true) {
            // 事件循环已运行：0ms 立即显示进度卡片（常驻置底 + MD3E 变形加载）
            if cfg_spawn.send_show_progress_card {
                toasts_poll.show_keyed(
                    &format!("正在发送到 {label_poll}…"),
                    &summary_poll,
                    "send",
                    0,
                    0,
                    &key_poll,
                    cfg_spawn.send_pin_progress_bottom,
                    true,
                    true,
                );
            }
            let tx = tx.clone();
            let files = files_spawn.clone();
            let device_id = cfg_spawn.device_id.clone();
            let device_label = cfg_spawn.device_label.clone();
            let cli_path = cfg_spawn.kdeconnect_cli_path.clone();
            let _ = std::thread::Builder::new()
                .name("send-to-phone".to_string())
                .spawn(move || {
                    let result = send_to_phone::send_files_with(
                        &files,
                        &device_id,
                        &device_label,
                        &cli_path,
                    );
                    let _ = tx.send(result);
                });
            return;
        }
        let Ok(result) = rx.try_recv() else {
            return;
        };
        poll_inner.stop();
        let hold_ms = match result {
            Ok(report) => {
                if let Some((id, name)) = report.auto_device.clone() {
                    let mut updated = AppConfig::load_or_default(&base_poll);
                    updated.device_id = id;
                    updated.device_label = name;
                    let _ = updated.save(&base_poll);
                }
                toasts_poll.finish_by_key(
                    &key_poll,
                    &report.title,
                    &report.body,
                    "check",
                    1,
                    success_ms,
                );
                if sound_enabled {
                    play_alert_preset(&send_sound_preset, &sound_file, &base_poll);
                }
                success_ms + 350
            }
            Err(err) => {
                toasts_poll.finish_by_key(
                    &key_poll,
                    &format!("发送到 {} 失败", label_poll),
                    &err,
                    "error",
                    2,
                    failure_ms,
                );
                failure_ms + 350
            }
        };
        Timer::single_shot(Duration::from_millis(hold_ms), || {
            let _ = slint::quit_event_loop();
        });
    });

    let _ = slint::run_event_loop_until_quit();
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 最早期（创建任何窗口之前）：DPI 感知双保险，同时配合 app.manifest 的 PerMonitorV2。
    let dpi_init = runtime_env::init_dpi_awareness();
    // 固定选用 winit + Skia 硬件加速抗锯齿后端；若旧文档遗留的 software 环境变量干扰，显式后端优先。
    let backend_result = slint::BackendSelector::new()
        .backend_name("winit".to_string())
        .renderer_name("skia".to_string())
        .select();
    let (backend_ok, backend_err) = match &backend_result {
        Ok(()) => (true, String::new()),
        Err(err) => (false, err.to_string()),
    };
    if backend_result.is_err() {
        // 极端情况下退回到编译期默认后端，保证应用仍可启动。
        let _ = slint::BackendSelector::new().select();
    }
    // 启动时创建隐藏的 WS_POPUP owner 窗口（Toast / 关机胶囊永不进入任务栏与 Alt+Tab）
    theme::init_overlay_owner();
    let base_dir = app_base_dir();
    let active_renderer = if backend_ok {
        "winit-skia".to_string()
    } else {
        system_font::active_renderer_name_for_log()
    };
    runtime_env::write_startup_env_log(
        &base_dir,
        &dpi_init,
        backend_ok,
        &backend_err,
        &active_renderer,
    );
    let initial_cfg = AppConfig::load_or_default(&base_dir);
    // 系统字体解析只在启动阶段执行一次并缓存；关闭时保持 Slint 原始默认字体
    let _ = system_font::initialize(initial_cfg.follow_system_font, &base_dir);
    // MD3E 全局主题预设与深浅模式偏好（默认云海蓝 + 跟随系统）
    theme::initialize(&initial_cfg.theme_mode, &initial_cfg.theme_preset);

    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    // 启动环境自检：不创建窗口，写出 startup_env.log / system_font.log 供 CI 与验收审计。
    if cli_args.iter().any(|a| a == "--env-check") {
        std::thread::sleep(Duration::from_millis(350));
        runtime_env::log_memory(&base_dir, "env_check");
        return Ok(());
    }

    // 命令行模式：md3-notify.exe --send <file>（右键「发送到手机」快捷方式无黑框调用）
    if let Some(files) = parse_send_mode_args(&cli_args) {
        return run_send_cli_mode(&base_dir, initial_cfg, files);
    }
    if let Some(txt_path) = parse_txt_editor_arg(&cli_args) {
        return run_txt_editor_cli_mode(&initial_cfg, txt_path);
    }

    // 开机自启默认开启：启动时以配置的 AutoStart 为准同步 HKCU Run（exe 移动后自动修正旧路径）
    if initial_cfg.autostart {
        let _ = tray::set_autostart(true);
    } else {
        let _ = tray::set_autostart(false);
    }

    let cfg = Rc::new(RefCell::new(initial_cfg));
    let startup = cfg.borrow().clone();
    let history = Rc::new(RefCell::new(HistoryStore::new(
        &base_dir,
        startup.history_max_items,
    )));

    // 通知卡片栈：sonner 式层叠 + floating-ui 式贴边钳制（纯 Slint 窗口，无 WebView）
    let toasts = Rc::new(ToastManager::new(settings::toast_settings_from_config(
        &startup,
    )));

    // 内置 Rust KDE Connect（实验）：直接与手机官方 KDE Connect 通信
    let (kde_ipc_port, kde_ipc_rx) = match start_kde_ipc_listener() {
        Some((port, rx)) => (port, Some(rx)),
        None => (0, None),
    };
    let kde_builtin: Rc<RefCell<Option<KdeService>>> = Rc::new(RefCell::new(None));
    let kde_builtin_status: Rc<RefCell<String>> = Rc::new(RefCell::new("未启用".to_string()));
    restart_kde_builtin_service(
        &kde_builtin,
        &kde_builtin_status,
        &startup,
        &base_dir,
        &toasts,
        kde_ipc_port,
    );
    let kde_send_ipc_rx: Rc<RefCell<Option<Receiver<Vec<String>>>>> =
        Rc::new(RefCell::new(kde_ipc_rx));

    let mut app_tray = tray::build_tray(&startup)?;
    app_tray.set_sunshine_state(sunshine::query_service_state());

    // 启动提示（不预热历史 / 设置窗口）
    toasts.show(
        "MD3 Notify (Rust)",
        &format!(
            "v{} 已启动 · 历史上限{}条（无预热）",
            env!("CARGO_PKG_VERSION"),
            startup.history_max_items
        ),
        "就绪",
        startup.clip_display_ms.max(1500),
    );

    // 文件夹监控（ReadDirectoryChangesW）
    let mut watcher_opt = if startup.watch_folders_enabled {
        FolderWatchHandle::start(
            &startup.watch_folders,
            startup.watch_folders_include_subdirs,
        )
        .ok()
        .flatten()
    } else {
        None
    };

    // 剪贴板事件监听（隐藏消息窗口 + AddClipboardFormatListener，事件驱动）
    let mut clipboard_opt = match ClipboardWatchHandle::start() {
        Ok(handle) => Some(handle),
        Err(err) => {
            toasts.show("剪贴板监听不可用", &err, "剪贴板", 2600);
            None
        }
    };

    // 全局热键（RegisterHotKey，默认 Alt+.）
    let hotkey_opt = match HotkeyHandle::start(&startup.toggle_hotkey) {
        Ok(handle) => Some(handle),
        Err(err) => {
            toasts.show("全局热键未注册", &err, "热键", 2600);
            None
        }
    };

    // WinRT 通知监听（后台线程持续拉取 + 事件唤醒 → channel → 主线程 poll_timer）
    let notif_handle = Rc::new(NotifWatchHandle::start(startup.watched_apps.clone()));

    // Syncthing 轻量化托管（静默拉起/关闭本地现有 syncthing.exe）
    let syncthing = Rc::new(RefCell::new(SyncthingManager::new(
        base_dir.clone(),
        startup.syncthing_exe_path.clone(),
        startup.syncthing_web_url.clone(),
    )));
    syncthing.borrow_mut().set_options(
        startup.syncthing_exe_path.clone(),
        startup.syncthing_home_dir.clone(),
        startup.syncthing_web_url.clone(),
        startup.syncthing_api_key.clone(),
    );
    if startup.auto_start_syncthing {
        if let Err(err) = syncthing.borrow_mut().start() {
            toasts.show_toned("Syncthing 自动启动失败", &err, "error", 4200, 2);
        }
    }
    let syncthing_main = Rc::clone(&syncthing);

    // 按需历史窗口（首次点击托盘「通知历史」才创建）
    let history_window: Rc<RefCell<Option<HistoryWindow>>> = Rc::new(RefCell::new(None));
    let history_view: Rc<RefCell<HistoryViewState>> =
        Rc::new(RefCell::new(HistoryViewState::default()));
    let history_close = Rc::new(Cell::new(false));
    let self_copied: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    // 按需设置窗口（首次点击托盘「设置」才创建，关闭后销毁；KDE 设备列表再延迟到切页加载）
    let settings_window: Rc<RefCell<Option<SettingsWindow>>> = Rc::new(RefCell::new(None));
    let settings_close = Rc::new(Cell::new(false));
    let settings_action = Rc::new(Cell::new(SettingsAction::None));
    let kde_state: Rc<RefCell<KdeDeviceState>> = Rc::new(RefCell::new(KdeDeviceState::default()));
    let settings_aux: Rc<RefCell<SettingsAuxState>> =
        Rc::new(RefCell::new(SettingsAuxState::default()));
    let syncthing_page: Rc<RefCell<SyncthingPageState>> =
        Rc::new(RefCell::new(SyncthingPageState::default()));

    // 按需剪贴板编辑窗口（首次点击剪贴板卡片/历史剪贴板条目时创建，关闭即销毁）
    let editor_window: Rc<RefCell<Option<EditorWindow>>> = Rc::new(RefCell::new(None));
    let editor_close = Rc::new(Cell::new(false));
    let editor_action = Rc::new(Cell::new(EditorAction::None));
    let editor_request: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    // 按需通知直接回复窗口（从 KDE 通知卡「回复」按钮打开，关闭即隐藏复用）
    let reply_window: Rc<RefCell<Option<ReplyWindow>>> = Rc::new(RefCell::new(None));
    let reply_close = Rc::new(Cell::new(false));
    let reply_send = Rc::new(Cell::new(false));
    let reply_request: Rc<RefCell<Option<PendingReply>>> = Rc::new(RefCell::new(None));

    // 定时关机与倒计时悬浮胶囊（按需创建；退出 / 重启清理）
    let shutdown_mgr = Rc::new(RefCell::new(ShutdownManager::default()));
    let shutdown_main = Rc::clone(&shutdown_mgr);

    let mut scrcpy_ctrl = ScrcpyController::new();

    let open_cfg_id = app_tray.open_config.id().clone();
    let open_hist_id = app_tray.open_history.id().clone();
    let open_settings_id = app_tray.open_settings.id().clone();
    let toggle_id = app_tray.toggle_scrcpy.id().clone();
    let auto_open_scrcpy_id = app_tray.auto_open_scrcpy.id().clone();
    let pause_clipboard_id = app_tray.pause_clipboard.id().clone();
    let pause_other_id = app_tray.pause_other.id().clone();
    let mute_sound_id = app_tray.mute_sound.id().clone();
    let test_notif_id = app_tray.test_notif.id().clone();
    let test_send_anim_id = app_tray.test_send_anim.id().clone();
    let clear_history_id = app_tray.clear_history.id().clone();
    let autostart_id = app_tray.autostart.id().clone();
    let open_base_dir_id = app_tray.open_base_dir.id().clone();
    let restart_app_id = app_tray.restart_app.id().clone();
    let syncthing_toggle_id = app_tray.syncthing_toggle.id().clone();
    let syncthing_console_id = app_tray.syncthing_console.id().clone();
    let sunshine_console_id = app_tray.sunshine_console.id().clone();
    let sunshine_start_id = app_tray.sunshine_start.id().clone();
    let sunshine_stop_id = app_tray.sunshine_stop.id().clone();
    let sunshine_restart_id = app_tray.sunshine_restart.id().clone();
    let shutdown_1m_id = app_tray.shutdown_1m.id().clone();
    let shutdown_5m_id = app_tray.shutdown_5m.id().clone();
    let shutdown_15m_id = app_tray.shutdown_15m.id().clone();
    let shutdown_30m_id = app_tray.shutdown_30m.id().clone();
    let shutdown_1h_id = app_tray.shutdown_1h.id().clone();
    let shutdown_2h_id = app_tray.shutdown_2h.id().clone();
    let shutdown_now_id = app_tray.shutdown_now.id().clone();
    let shutdown_cancel_id = app_tray.shutdown_cancel.id().clone();
    let quit_id = app_tray.quit.id().clone();
    let cfg_path = AppConfig::config_path(&base_dir);

    let poll_timer = Timer::default();
    let poll_history = Rc::clone(&history);
    let poll_history_window = Rc::clone(&history_window);
    let poll_history_view = Rc::clone(&history_view);
    let poll_history_close = Rc::clone(&history_close);
    let poll_self_copied = Rc::clone(&self_copied);
    let poll_toasts = Rc::clone(&toasts);
    let poll_cfg = Rc::clone(&cfg);
    let poll_syncthing = Rc::clone(&syncthing);
    let poll_settings_window = Rc::clone(&settings_window);
    let poll_settings_close = Rc::clone(&settings_close);
    let poll_settings_action = Rc::clone(&settings_action);
    let poll_kde_state = Rc::clone(&kde_state);
    let poll_kde_builtin = Rc::clone(&kde_builtin);
    let poll_kde_builtin_status = Rc::clone(&kde_builtin_status);
    let poll_kde_send_ipc = Rc::clone(&kde_send_ipc_rx);
    let poll_settings_aux = Rc::clone(&settings_aux);
    let poll_syncthing_page = Rc::clone(&syncthing_page);
    let poll_notif_handle = Rc::clone(&notif_handle);
    let poll_editor_window = Rc::clone(&editor_window);
    let poll_editor_close = Rc::clone(&editor_close);
    let poll_editor_action = Rc::clone(&editor_action);
    let poll_editor_request = Rc::clone(&editor_request);
    let poll_reply_window = Rc::clone(&reply_window);
    let poll_reply_close = Rc::clone(&reply_close);
    let poll_reply_send = Rc::clone(&reply_send);
    let poll_reply_request = Rc::clone(&reply_request);
    let poll_shutdown = Rc::clone(&shutdown_mgr);
    let poll_base_dir = base_dir.clone();
    let mut sunshine_ticks: u32 = 0;
    let mut last_sunshine_state: Option<sunshine::ServiceState> = None;
    let mut last_shutdown_secs: Option<u64> = None;
    let mut theme_ticks: u32 = 0;
    let mut last_theme = theme::snapshot();
    let mut adb_rx: Option<Receiver<Vec<AdbDevice>>> = None;
    let mut adb_ticks: u32 = 0;
    let mut adb_next_refresh: u32 = 0;
    let mut notif_warned = false;
    let mut notif_error_shown = false;
    let mut sendto_repaired = false;
    let mut editor_prewarmed = false;
    let mut startup_memory_logged = false;
    let mut last_kde_ui_sig = String::new();

    poll_timer.start(
        TimerMode::Repeated,
        Duration::from_millis(250),
        move || {
            // 0. 系统深浅主题 / 阴影 / 设置页主题预设变化热更新（每2秒检查系统主题；设置页修改立即触发）
            theme_ticks = theme_ticks.wrapping_add(1);
            if !startup_memory_logged && theme_ticks >= 8 {
                startup_memory_logged = true;
                runtime_env::log_memory(&poll_base_dir, "idle_2s");
            }
            if theme_ticks % 8 == 0 || theme::take_dirty() {
                let snap = theme::snapshot();
                if snap != last_theme {
                    last_theme = snap.clone();
                    poll_toasts.apply_theme(&snap);
                    if let Some(win) = poll_history_window.borrow().as_ref() {
                        theme::apply_to_history(win, &snap);
                    }
                    if let Some(win) = poll_settings_window.borrow().as_ref() {
                        theme::apply_to_settings(win, &snap);
                    }
                    if let Some(win) = poll_editor_window.borrow().as_ref() {
                        theme::apply_to_editor(win, &snap);
                    }
                    poll_shutdown.borrow().apply_theme(&snap);
                }
            }

            // 0.9 启动后自动检测并修复 SendTo「发送到手机」快捷方式（旧 PowerShell / 旧路径）
            if !sendto_repaired && theme_ticks >= 2 {
                sendto_repaired = true;
                let (ok, _) = send_to_phone::query_sendto_shortcut();
                if !ok {
                    if let Err(err) = send_to_phone::create_or_repair_sendto_shortcut() {
                        poll_toasts.show_toned(
                            "「发送到手机」快捷方式修复失败",
                            &err,
                            "error",
                            4200,
                            2,
                        );
                    }
                }
            }

            // 1. 设置窗口动作（取消 / 应用 / 保存）
            let pending_action = poll_settings_action.replace(SettingsAction::None);
            match pending_action {
                SettingsAction::Cancel => {
                    poll_settings_close.set(true);
                }
                SettingsAction::Apply | SettingsAction::Save => {
                    let old_cfg_snapshot = poll_cfg.borrow().clone();
                    let guard = poll_settings_window.borrow();
                    if let Some(window) = guard.as_ref() {
                        match apply_settings_change(
                            window,
                            &poll_base_dir,
                            &poll_cfg,
                            &poll_history,
                            &poll_toasts,
                            &poll_syncthing,
                            &poll_history_window,
                            &poll_history_view,
                            &mut watcher_opt,
                            &poll_notif_handle,
                        ) {
                            Ok(new_cfg) => {
                                let kde_restart_needed = old_cfg_snapshot.kde_builtin_enabled
                                    != new_cfg.kde_builtin_enabled
                                    || old_cfg_snapshot.kde_builtin_auto_accept
                                        != new_cfg.kde_builtin_auto_accept
                                    || old_cfg_snapshot.kde_builtin_device_name
                                        != new_cfg.kde_builtin_device_name
                                    || old_cfg_snapshot.kde_builtin_receive_dir
                                        != new_cfg.kde_builtin_receive_dir
                                    || old_cfg_snapshot.kde_runcommand_enabled
                                        != new_cfg.kde_runcommand_enabled
                                    || old_cfg_snapshot.kde_runcommand_commands
                                        != new_cfg.kde_runcommand_commands;
                                if kde_restart_needed
                                    || (new_cfg.kde_builtin_enabled
                                        && poll_kde_builtin.borrow().is_none())
                                {
                                    restart_kde_builtin_service(
                                        &poll_kde_builtin,
                                        &poll_kde_builtin_status,
                                        &new_cfg,
                                        &poll_base_dir,
                                        &poll_toasts,
                                        kde_ipc_port,
                                    );
                                    window.set_kde_builtin_status(SharedString::from(
                                        poll_kde_builtin_status.borrow().as_str(),
                                    ));
                                }
                                sync_kde_builtin_ui(
                                    &window,
                                    poll_kde_builtin.borrow().as_ref(),
                                    &new_cfg,
                                    &poll_base_dir,
                                );
                                app_tray.sync_from_config(&new_cfg);
                                adb_next_refresh = 0;
                                poll_syncthing_page.borrow_mut().next_refresh = Some(Instant::now());
                                window.set_scrcpy_args_text(SharedString::from(new_cfg.scrcpy_args.as_str()));
                                let actual_autostart = tray::autostart_enabled();
                                app_tray.autostart.set_checked(actual_autostart);
                                window.set_autostart_enabled(actual_autostart);
                                if pending_action == SettingsAction::Save {
                                    poll_toasts.show(
                                        "设置已保存",
                                        "配置已写入 md3_config.json",
                                        "设置",
                                        1800,
                                    );
                                    poll_settings_close.set(true);
                                } else {
                                    poll_toasts.show(
                                        "设置已应用",
                                        "配置已保存并立即生效；全局热键与监听应用列表将在下次启动生效",
                                        "设置",
                                        2200,
                                    );
                                }
                            }
                            Err(err) => {
                                poll_toasts.show("保存设置失败", &err, "设置", 3000);
                            }
                        }
                    }
                }
                SettingsAction::None => {}
            }

            // 启动后空闲时预创建隐藏编辑窗口（屏幕外 show→hide），确保首次点击也秒开
            if !editor_prewarmed && theme_ticks >= 1 {
                editor_prewarmed = true;
                prewarm_editor_window(
                    &poll_editor_window,
                    &poll_editor_close,
                    &poll_editor_action,
                    &poll_toasts,
                );
            }

            // 0.05 剪贴板编辑窗口动作（取消 / 保存并复制 / 保存为 TXT）
            let editor_pending = poll_editor_action.replace(EditorAction::None);
            match editor_pending {
                EditorAction::Cancel => {
                    poll_editor_close.set(true);
                }
                EditorAction::SaveAndCopy => {
                    let text = poll_editor_window
                        .borrow()
                        .as_ref()
                        .map(|win| win.get_edit_text().to_string());
                    if let Some(text) = text {
                        copy_history_text(
                            &text,
                            "已复制到剪贴板",
                            &poll_self_copied,
                            &poll_toasts,
                        );
                        if !text.trim().is_empty() {
                            let preview = preview_text(&text, 120);
                            poll_history.borrow_mut().push_with(
                                "clip",
                                "剪贴板",
                                "剪贴板已更新",
                                &preview,
                                &text,
                                None,
                            );
                            refresh_open_history(
                                &poll_history_window,
                                &poll_history,
                                &poll_history_view,
                            );
                        }
                        poll_editor_close.set(true);
                    }
                }
                EditorAction::SaveTxt => {
                    let text = poll_editor_window
                        .borrow()
                        .as_ref()
                        .map(|win| win.get_edit_text().to_string());
                    if let Some(text) = text {
                        let default_name = format!(
                            "剪贴板_{}.txt",
                            chrono::Local::now().format("%Y%m%d_%H%M%S")
                        );
                        if let Some(path) = pick_save_txt_dialog(&default_name) {
                            match std::fs::write(&path, text.as_bytes()) {
                                Ok(()) => {
                                    let name = Path::new(&path)
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| path.clone());
                                    poll_toasts.show_toned(
                                        "已保存为 TXT",
                                        &format!("{name} 已写入磁盘"),
                                        "check",
                                        2400,
                                        1,
                                    );
                                    poll_editor_close.set(true);
                                }
                                Err(err) => {
                                    poll_toasts.show_toned(
                                        "保存 TXT 失败",
                                        &err.to_string(),
                                        "error",
                                        3600,
                                        2,
                                    );
                                }
                            }
                        }
                    }
                }
                EditorAction::None => {}
            }
            if poll_editor_close.replace(false) {
                if let Some(win) = poll_editor_window.borrow().as_ref() {
                    save_editor_geometry(win, &poll_cfg, &poll_base_dir);
                    let _ = win.hide();
                }
                theme::trim_working_set();
            }
            // 通知直接回复窗口：发送 / 关闭
            if poll_reply_send.replace(false) {
                let text = poll_reply_window
                    .borrow()
                    .as_ref()
                    .map(|w| w.get_reply_text().to_string())
                    .unwrap_or_default();
                let message = text.trim().to_string();
                if message.is_empty() {
                    poll_toasts.show("回复内容为空", "请输入要发给手机的内容再发送", "通知", 2200);
                } else if let Some(pending) = poll_reply_request.borrow_mut().take() {
                    let result = if let Some(svc) = poll_kde_builtin.borrow().as_ref() {
                        svc.send_notification_reply(
                            &pending.device_id,
                            &pending.request_reply_id,
                            &message,
                        )
                    } else {
                        Err("内置 KDE Connect 未启用，无法发送回复".to_string())
                    };
                    match result {
                        Ok(()) => {
                            if let Some(win) = poll_reply_window.borrow().as_ref() {
                                let _ = win.hide();
                            }
                            poll_toasts.show_toned("回复已发送", "已通过手机通知直接回复", "check", 2000, 1);
                            theme::trim_working_set();
                        }
                        Err(err) => {
                            *poll_reply_request.borrow_mut() = Some(pending);
                            poll_toasts.show_toned("回复失败", &err, "error", 4000, 2);
                        }
                    }
                } else if let Some(win) = poll_reply_window.borrow().as_ref() {
                    let _ = win.hide();
                }
            }
            if poll_reply_close.replace(false) {
                poll_reply_request.borrow_mut().take();
                if let Some(win) = poll_reply_window.borrow().as_ref() {
                    let _ = win.hide();
                }
                theme::trim_working_set();
            }
            if let Some(text) = poll_editor_request.borrow_mut().take() {
                open_editor_window(
                    &poll_editor_window,
                    &poll_editor_close,
                    &poll_editor_action,
                    &text,
                    &poll_toasts,
                    &poll_cfg,
                );
            }

            // 0.1 历史窗口关闭后释放引用（无预热、关闭即销毁）
            if poll_history_close.replace(false) {
                let geometry = poll_history_window.borrow().as_ref().and_then(|win| {
                    let pos = win.window().position();
                    let size = win.window().size();
                    if size.width >= 200 && size.height >= 200 {
                        Some((pos.x, pos.y, size.width as i32, size.height as i32))
                    } else {
                        None
                    }
                });
                if let Some(win) = poll_history_window.borrow_mut().take() {
                    let _ = win.hide();
                    drop(win);
                }
                if let Some((x, y, w, h)) = geometry {
                    let mut cfg_now = poll_cfg.borrow_mut();
                    cfg_now.history_window_x = Some(x);
                    cfg_now.history_window_y = Some(y);
                    cfg_now.history_window_w = Some(w);
                    cfg_now.history_window_h = Some(h);
                    let _ = cfg_now.save(&poll_base_dir);
                }
                theme::trim_working_set();
            }

            // 0.12 本机 --send IPC：把发送请求交给运行中的内置 KDE Connect
            {
                let requests: Vec<Vec<String>> = {
                    let guard = poll_kde_send_ipc.borrow();
                    let mut list = Vec::new();
                    if let Some(rx) = guard.as_ref() {
                        while let Ok(files) = rx.try_recv() {
                            list.push(files);
                        }
                    }
                    list
                };
                for files in requests {
                    handle_kde_ipc_send(files, &poll_kde_builtin, &poll_cfg, &poll_toasts);
                }
            }
            // 0.15 内置 Rust KDE Connect：事件分发（通知/剪贴板/文件/配对状态）
            {
                let guard = poll_kde_builtin.borrow();
                if let Some(service) = guard.as_ref() {
                    pump_kde_builtin_events(
                        service,
                        &poll_cfg,
                        &poll_base_dir,
                        &poll_toasts,
                        &poll_history,
                        &poll_history_window,
                        &poll_history_view,
                        &poll_self_copied,
                    );
                    let status = service.status_text();
                    *poll_kde_builtin_status.borrow_mut() = status.clone();
                    if let Some(win) = poll_settings_window.borrow().as_ref() {
                        if win.get_kde_builtin_status().to_string() != status {
                            win.set_kde_builtin_status(SharedString::from(status.as_str()));
                        }
                    }
                } else if let Some(win) = poll_settings_window.borrow().as_ref() {
                    let status = poll_kde_builtin_status.borrow().clone();
                    if win.get_kde_builtin_status().to_string() != status {
                        win.set_kde_builtin_status(SharedString::from(status.as_str()));
                    }
                }
                if theme_ticks % 4 == 0 {
                    let cfg_now = poll_cfg.borrow();
                    let mut sig = String::new();
                    if let Some(svc) = guard.as_ref() {
                        for (id, name, connected) in svc.paired_devices() {
                            sig.push_str(&format!("{}|{}|{};", id, name, connected));
                        }
                        for (id, name) in svc.pending_pairings() {
                            sig.push_str(&format!("?{}|{};", id, name));
                        }
                        sig.push_str(&svc.receive_dir(&poll_base_dir.join("kde")).to_string_lossy());
                    } else {
                        sig.push_str("none;");
                    }
                    sig.push_str(cfg_now.kde_builtin_receive_dir.trim());
                    sig.push('|');
                    sig.push_str(cfg_now.kde_builtin_target_id.trim());
                    if sig != last_kde_ui_sig {
                        if let Some(win) = poll_settings_window.borrow().as_ref() {
                            sync_kde_builtin_ui(win, guard.as_ref(), &cfg_now, &poll_base_dir);
                            last_kde_ui_sig = sig;
                        }
                    }
                }
            }
            // 0.2 KDE 设备懒加载结果轮询（只在设置窗口存在时）
            {
                let guard = poll_settings_window.borrow();
                if let Some(win) = guard.as_ref() {
                    poll_kde_load(&poll_kde_state, Some(win));
                }
            }
            // 0.22 Syncthing 独立页：后台快照 / 修改动作 / 服务停止结果轮询与定时刷新
            {
                let guard = poll_settings_window.borrow();
                poll_syncthing_ui(
                    &poll_syncthing_page,
                    guard.as_ref(),
                    &poll_syncthing,
                    &poll_toasts,
                    &poll_base_dir,
                );
            }
            // 0.25 设置页 ADB 设备异步刷新结果 & 通知权限状态实时同步
            {
                let incoming = {
                    let aux = poll_settings_aux.borrow();
                    aux.adb_rx
                        .as_ref()
                        .and_then(|rx| rx.try_recv().ok())
                        .map(|(generation, result)| (generation, result))
                };
                if let Some((generation, result)) = incoming {
                    let mut aux = poll_settings_aux.borrow_mut();
                    if generation == aux.adb_generation {
                        aux.adb_rx = None;
                        aux.adb_loading = false;
                        match result {
                            Ok(devices) => {
                                let count = devices.len();
                                aux.adb_devices = devices;
                                let labels: Vec<SharedString> = aux
                                    .adb_devices
                                    .iter()
                                    .map(|d| SharedString::from(d.display_label()))
                                    .collect();
                                let current_serial = poll_settings_window
                                    .borrow()
                                    .as_ref()
                                    .map(|w| w.get_primary_serial().to_string())
                                    .unwrap_or_default();
                                let selected = aux
                                    .adb_devices
                                    .iter()
                                    .position(|d| d.serial.eq_ignore_ascii_case(current_serial.trim()))
                                    .map(|idx| idx as i32)
                                    .unwrap_or(-1);
                                drop(aux);
                                if let Some(win) = poll_settings_window.borrow().as_ref() {
                                    win.set_adb_loading(false);
                                    win.set_adb_device_labels(ModelRc::new(VecModel::from(labels)));
                                    win.set_adb_device_index(selected);
                                    win.set_adb_device_count(count as i32);
                                    win.set_adb_status(SharedString::from(format!("{count} 台")));
                                }
                            }
                            Err(err) => {
                                drop(aux);
                                if let Some(win) = poll_settings_window.borrow().as_ref() {
                                    win.set_adb_loading(false);
                                    win.set_adb_device_labels(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
                                    win.set_adb_device_index(-1);
                                    win.set_adb_device_count(0);
                                    win.set_adb_status(SharedString::from(err));
                                }
                            }
                        }
                    }
                }
                // 0.26 关于页：检查更新结果轮询
                {
                    let incoming = {
                        let aux = poll_settings_aux.borrow();
                        match aux.update_rx.as_ref().map(|rx| rx.try_recv()) {
                            Some(Ok(result)) => Some(result),
                            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                                Some(Err("检查更新线程意外中断".to_string()))
                            }
                            _ => None,
                        }
                    };
                    if let Some(result) = incoming {
                        let mut aux = poll_settings_aux.borrow_mut();
                        aux.update_rx = None;
                        aux.update_checking = false;
                        drop(aux);
                        if let Some(win) = poll_settings_window.borrow().as_ref() {
                            win.set_update_checking(false);
                            match result {
                                Ok(update_check::CheckOutcome::UpToDate { current, latest }) => {
                                    win.set_update_available(false);
                                    win.set_update_release_url(SharedString::from(""));
                                    let text = if current == latest {
                                        format!("当前已是最新版本（v{current}）")
                                    } else {
                                        format!(
                                            "当前已是最新版本（当前 v{current}，最新 v{latest}）"
                                        )
                                    };
                                    win.set_update_status(SharedString::from(text));
                                }
                                Ok(update_check::CheckOutcome::UpdateAvailable(release)) => {
                                    let tag = format!("v{}", release.version);
                                    win.set_update_available(true);
                                    win.set_update_release_url(SharedString::from(release.html_url));
                                    win.set_update_status(SharedString::from(format!(
                                        "发现新版本 {tag}，点击右侧「前往下载」"
                                    )));
                                }
                                Err(err) => {
                                    win.set_update_available(false);
                                    win.set_update_release_url(SharedString::from(""));
                                    win.set_update_status(SharedString::from(format!(
                                        "检查更新失败：{err}"
                                    )));
                                }
                            }
                        }
                    }
                }
                if let Some(win) = poll_settings_window.borrow().as_ref() {
                    win.set_notif_status_text(SharedString::from(poll_notif_handle.status_text()));
                    win.set_notif_status_code(poll_notif_handle.status_code());
                }
            }

            // 1. 处理托盘左键点击（直接切换投屏）与右键菜单事件
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    let cfg_now = poll_cfg.borrow();
                    apply_scrcpy_toggle(
                        &mut scrcpy_ctrl,
                        &mut app_tray,
                        &poll_toasts,
                        &poll_base_dir,
                        &cfg_now,
                    );
                }
            }
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if let Some(serial) = ev.id.0.strip_prefix("scrcpy-device:") {
                    if !serial.is_empty() {
                        let cfg_now = poll_cfg.borrow().clone();
                        apply_scrcpy_serial(&mut scrcpy_ctrl, &mut app_tray, &poll_toasts, &poll_base_dir, &cfg_now, serial);
                    }
                    continue;
                }
                if ev.id == quit_id {
                    poll_shutdown.borrow_mut().cleanup();
                    poll_syncthing.borrow_mut().shutdown();
                    capture_scrcpy_positions(&mut scrcpy_ctrl, &poll_cfg, &poll_base_dir);
                    scrcpy_ctrl.shutdown_all();
                    let _ = slint::quit_event_loop();
                    continue;
                } else if ev.id == open_cfg_id {
                    let _ = std::process::Command::new("notepad.exe").arg(&cfg_path).spawn();
                } else if ev.id == open_hist_id {
                    open_history_window(
                        &poll_history_window,
                        &poll_history,
                        &poll_history_view,
                        &poll_self_copied,
                        &poll_history_close,
                        &poll_toasts,
                        &poll_cfg,
                        &poll_editor_request,
                    );
                } else if ev.id == open_settings_id {
                    open_settings_window(
                        &poll_settings_window,
                        &poll_settings_close,
                        &poll_settings_action,
                        &poll_kde_state,
                        &poll_settings_aux,
                        &poll_syncthing_page,
                        &poll_syncthing,
                        &poll_self_copied,
                        &poll_cfg,
                        &poll_toasts,
                        &poll_notif_handle,
                        &poll_kde_builtin,
                        &poll_kde_builtin_status,
                        kde_ipc_port,
                        &poll_base_dir,
                    );
                } else if ev.id == toggle_id {
                    let cfg_now = poll_cfg.borrow();
                    apply_scrcpy_toggle(
                        &mut scrcpy_ctrl,
                        &mut app_tray,
                        &poll_toasts,
                        &poll_base_dir,
                        &cfg_now,
                    );
                } else if ev.id == auto_open_scrcpy_id {
                    let desired = app_tray.auto_open_scrcpy.is_checked();
                    {
                        let mut cfg_now = poll_cfg.borrow_mut();
                        cfg_now.auto_open_scrcpy = desired;
                        let _ = cfg_now.save(&poll_base_dir);
                    }
                    poll_toasts.show(
                        if desired { "已开启连接时自动投屏" } else { "已关闭连接时自动投屏" },
                        if desired { "AutoOpenScrcpy 已写入配置" } else { "AutoOpenScrcpy 已关闭" },
                        "投屏",
                        1700,
                    );
                } else if ev.id == pause_clipboard_id {
                    let desired = app_tray.pause_clipboard.is_checked();
                    {
                        let mut cfg_now = poll_cfg.borrow_mut();
                        cfg_now.pause_clipboard_notifications = desired;
                        let _ = cfg_now.save(&poll_base_dir);
                    }
                    poll_toasts.show(
                        if desired { "已暂停剪贴板通知" } else { "已恢复剪贴板通知" },
                        "立即生效，无需重启",
                        "剪贴板",
                        1700,
                    );
                } else if ev.id == pause_other_id {
                    let desired = app_tray.pause_other.is_checked();
                    {
                        let mut cfg_now = poll_cfg.borrow_mut();
                        cfg_now.pause_other_notifications = desired;
                        let _ = cfg_now.save(&poll_base_dir);
                    }
                    poll_toasts.show(
                        if desired { "已暂停其它通知" } else { "已恢复其它通知" },
                        "其它通知与文件夹通知立即生效",
                        "通知",
                        1700,
                    );
                } else if ev.id == mute_sound_id {
                    let desired = app_tray.mute_sound.is_checked();
                    {
                        let mut cfg_now = poll_cfg.borrow_mut();
                        cfg_now.mute_notification_sounds = desired;
                        let _ = cfg_now.save(&poll_base_dir);
                    }
                    poll_toasts.show(
                        if desired { "已静音提示音" } else { "已恢复提示音" },
                        "立即生效，无需重启",
                        "通知",
                        1700,
                    );
                } else if ev.id == test_notif_id {
                    let cfg_now = poll_cfg.borrow().clone();
                    preview_other_notification(&poll_toasts, &poll_base_dir, &cfg_now);
                } else if ev.id == test_send_anim_id {
                    let cfg_now = poll_cfg.borrow().clone();
                    preview_send_animation(&poll_toasts, &poll_base_dir, &cfg_now);
                } else if ev.id == clear_history_id {
                    poll_history.borrow_mut().clear();
                    refresh_open_history(&poll_history_window, &poll_history, &poll_history_view);
                    poll_toasts.show("通知历史已清空", "全部历史记录已删除", "历史", 1600);
                } else if ev.id == autostart_id {
                    let desired = app_tray.autostart.is_checked();
                    match tray::set_autostart(desired) {
                        Ok(()) => {
                            {
                                let mut cfg_now = poll_cfg.borrow_mut();
                                cfg_now.autostart = desired;
                                let _ = cfg_now.save(&poll_base_dir);
                            }
                            if let Some(win) = poll_settings_window.borrow().as_ref() {
                                win.set_autostart_enabled(desired);
                            }
                            poll_toasts.show(
                                if desired { "已开启开机自启" } else { "已关闭开机自启" },
                                if desired {
                                    "已写入 HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
                                } else {
                                    "已从 HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run 移除"
                                },
                                "设置",
                                1800,
                            )
                        }
                        Err(err) => {
                            app_tray.autostart.set_checked(!desired);
                            if let Some(win) = poll_settings_window.borrow().as_ref() {
                                win.set_autostart_enabled(!desired);
                            }
                            poll_toasts.show_toned("开机自启设置失败", &err, "error", 3400, 2);
                        }
                    }
                } else if ev.id == open_base_dir_id {
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        let res = std::process::Command::new("explorer.exe")
                            .arg(&poll_base_dir)
                            .creation_flags(0x0800_0000)
                            .spawn();
                        if let Err(err) = res {
                            poll_toasts.show_toned(
                                "打开安装/配置目录失败",
                                &err.to_string(),
                                "error",
                                3000,
                                2,
                            );
                        }
                    }
                } else if ev.id == restart_app_id {
                    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).spawn()) {
                        Ok(_) => {
                            poll_shutdown.borrow_mut().cleanup();
                            poll_syncthing.borrow_mut().shutdown();
                            capture_scrcpy_positions(&mut scrcpy_ctrl, &poll_cfg, &poll_base_dir);
                            scrcpy_ctrl.shutdown_all();
                            let _ = slint::quit_event_loop();
                            continue;
                        }
                        Err(err) => {
                            poll_toasts.show_toned(
                                "重启程序失败",
                                &err.to_string(),
                                "error",
                                3000,
                                2,
                            );
                        }
                    }
                } else if ev.id == syncthing_toggle_id {
                    match poll_syncthing.borrow_mut().toggle() {
                        Ok(true) => poll_toasts.show_toned(
                            "Syncthing 已启动",
                            "已静默拉起本地 syncthing.exe（--no-browser --no-console）",
                            "check",
                            2000,
                            1,
                        ),
                        Ok(false) => poll_toasts.show(
                            "Syncthing 已停止",
                            "已关闭由本程序拉起的 syncthing.exe",
                            "Syncthing",
                            1800,
                        ),
                        Err(err) => poll_toasts.show_toned(
                            "Syncthing 启动失败",
                            &err,
                            "error",
                            4200,
                            2,
                        ),
                    }
                } else if ev.id == syncthing_console_id {
                    let ensured = poll_syncthing.borrow_mut().ensure_running_for_console();
                    match ensured {
                        Ok(()) => {
                            let web_url = poll_syncthing.borrow().web_url().to_string();
                            if let Err(err) = syncthing::open_web_console(&web_url) {
                                poll_toasts.show_toned(
                                    "Syncthing 控制台",
                                    &format!("打开失败：{err}"),
                                    "error",
                                    3200,
                                    2,
                                );
                            }
                        }
                        Err(err) => poll_toasts.show_toned(
                            "Syncthing 未运行",
                            &err,
                            "error",
                            4600,
                            2,
                        ),
                    }
                } else if ev.id == sunshine_console_id {
                    if let Err(err) = sunshine::open_console() {
                        poll_toasts.show(
                            "Sunshine 控制台",
                            &format!("打开失败：{err}"),
                            "Sunshine",
                            2400,
                        );
                    }
                } else if ev.id == sunshine_start_id
                    || ev.id == sunshine_stop_id
                    || ev.id == sunshine_restart_id
                {
                    let action = if ev.id == sunshine_start_id {
                        ServiceAction::Start
                    } else if ev.id == sunshine_stop_id {
                        ServiceAction::Stop
                    } else {
                        ServiceAction::Restart
                    };
                    if let Err(err) = sunshine::control_service(action) {
                        poll_toasts.show(
                            "Sunshine 服务",
                            &format!("{} SunshineService 失败：{err}", action.label()),
                            "Sunshine",
                            2400,
                        );
                    }
                } else if ev.id == shutdown_1m_id
                    || ev.id == shutdown_5m_id
                    || ev.id == shutdown_15m_id
                    || ev.id == shutdown_30m_id
                    || ev.id == shutdown_1h_id
                    || ev.id == shutdown_2h_id
                {
                    let secs = if ev.id == shutdown_1m_id {
                        60
                    } else if ev.id == shutdown_5m_id {
                        300
                    } else if ev.id == shutdown_15m_id {
                        900
                    } else if ev.id == shutdown_30m_id {
                        1800
                    } else if ev.id == shutdown_1h_id {
                        3600
                    } else {
                        7200
                    };
                    match poll_shutdown.borrow_mut().start(secs) {
                        Ok(()) => poll_toasts.show(
                            "定时关机已启动",
                            &format!("{}后关机，可在托盘菜单「定时关机 → 取消」中中止", shutdown::format_clock(secs)),
                            "关机",
                            2000,
                        ),
                        Err(err) => poll_toasts.show("定时关机", &err, "关机", 2800),
                    }
                } else if ev.id == shutdown_now_id {
                    if poll_shutdown.borrow_mut().confirm_and_shutdown_now() {
                        poll_toasts.show("正在关机", "已确认立即关机", "关机", 1800);
                    }
                } else if ev.id == shutdown_cancel_id {
                    poll_shutdown.borrow_mut().cancel();
                    last_shutdown_secs = None;
                    app_tray.set_shutdown_countdown(None);
                    poll_toasts.show("已取消定时关机", "倒计时与悬浮胶囊已清理", "关机", 1600);
                }
            }

            // 1.5 执行通知卡片点击动作（folder / clip / notif）
            for action in poll_toasts.drain_actions() {
                if let Some(which) = action.action_index {
                    if which == 2 {
                        let pending = PendingReply {
                            device_id: action.device_id.clone().unwrap_or_default(),
                            request_reply_id: action.request_reply_id.clone().unwrap_or_default(),
                            context_title: action.source.clone(),
                            context_body: preview_text(
                                action.full_text.as_deref().unwrap_or(""),
                                160,
                            ),
                        };
                        if pending.device_id.trim().is_empty()
                            || pending.request_reply_id.trim().is_empty()
                        {
                            poll_toasts.show_toned(
                                "无法回复",
                                "这条通知没有可用的回复通道",
                                "error",
                                2800,
                                2,
                            );
                        } else {
                            *poll_reply_request.borrow_mut() = Some(pending.clone());
                            open_reply_window(
                                &poll_reply_window,
                                &poll_reply_close,
                                &poll_reply_send,
                                &pending,
                                &poll_toasts,
                            );
                        }
                        continue;
                    }
                    let action_name = action.actions.get(which).cloned().unwrap_or_default();
                    let device_id = action.device_id.clone().unwrap_or_default();
                    let notification_id = action.notification_id.clone().unwrap_or_default();
                    if action_name.is_empty()
                        || device_id.trim().is_empty()
                        || notification_id.trim().is_empty()
                    {
                        poll_toasts.show_toned(
                            "无法执行通知动作",
                            "这条通知缺少动作或来源信息",
                            "error",
                            2800,
                            2,
                        );
                        continue;
                    }
                    let result = if let Some(svc) = poll_kde_builtin.borrow().as_ref() {
                        svc.send_notification_action(&device_id, &notification_id, &action_name)
                    } else {
                        Err("内置 KDE Connect 未启用".to_string())
                    };
                    match result {
                        Ok(()) => poll_toasts.show_toned(
                            "已执行通知动作",
                            &action_name,
                            "check",
                            1800,
                            1,
                        ),
                        Err(err) => poll_toasts.show_toned(
                            "通知动作失败",
                            &err,
                            "error",
                            3600,
                            2,
                        ),
                    }
                    continue;
                }
                match action.kind.as_str() {
                    "link" => {
                        let url = action
                            .target_path
                            .as_deref()
                            .or(action.full_text.as_deref())
                            .unwrap_or("")
                            .trim();
                        if url.is_empty() || !open_path_with_default(url) {
                            poll_toasts.show_toned(
                                "打开链接失败",
                                "无法调用系统默认浏览器打开该链接",
                                "error",
                                2800,
                                2,
                            );
                        }
                    }
                    "folder" => {
                        let open_direct = poll_cfg
                            .borrow()
                            .folder_click_action
                            .eq_ignore_ascii_case("open");
                        if let Some(path) = action.target_path.as_deref() {
                            if open_direct {
                                open_path_with_default(path);
                            } else {
                                reveal_in_explorer(path);
                            }
                        }
                    }
                    "clip" => {
                        let clip_action = poll_cfg.borrow().clip_click_action.clone();
                        if let Some(full) = action.full_text.as_deref() {
                            if clip_action.eq_ignore_ascii_case("copy") {
                                copy_history_text(
                                    full,
                                    "已复制到剪贴板",
                                    &poll_self_copied,
                                    &poll_toasts,
                                );
                            } else if clip_action.eq_ignore_ascii_case("txt") {
                                open_clipboard_as_txt(full, &poll_toasts);
                            } else {
                                // 点击剪贴板通知卡片：打开独立编辑窗口（保存并复制）
                                *poll_editor_request.borrow_mut() = Some(full.to_string());
                            }
                        }
                    }
                    "notif" => {
                        let source = action.source.trim();
                        let compact: String = source
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric())
                            .flat_map(|c| c.to_lowercase())
                            .collect();
                        let phone_notification = compact.contains("kdeconnect");
                        if phone_notification {
                            // 点击手机通知：已有投屏则唤起/置前；未投屏则自动拉起 scrcpy 并打开窗口
                            if !scrcpy_ctrl.show_existing() {
                                let cfg_now = poll_cfg.borrow().clone();
                                apply_scrcpy_toggle(
                                    &mut scrcpy_ctrl,
                                    &mut app_tray,
                                    &poll_toasts,
                                    &poll_base_dir,
                                    &cfg_now,
                                );
                            } else {
                                app_tray.set_scrcpy_state(scrcpy_ctrl.tray_state());
                            }
                        } else {
                            let mut focused = false;
                            if !source.is_empty() {
                                focused = scrcpy::focus_app_window(source);
                            }
                            if !focused {
                                let lower = source.to_lowercase();
                                if lower.contains("telegram") || lower.contains("ayu") {
                                    focused = scrcpy::focus_app_window("Telegram")
                                        || scrcpy::focus_app_window("AyuGram");
                                }
                            }
                            if !focused {
                                let _ = scrcpy_ctrl.show_existing();
                                app_tray.set_scrcpy_state(scrcpy_ctrl.tray_state());
                            }
                        }
                    }
                    _ => {}
                }
            }

            // 1.6 收集 scrcpy 冷启动早退 stderr 错误（3 秒内非 0 退出）→ 立即弹错误卡片
            for err in scrcpy_ctrl.drain_launch_errors() {
                let body = if err.to_ascii_lowercase().contains("multiple") {
                    format!(
                        "{err}\n请点击托盘「投屏指定设备 ▸」选择设备，或在设置「投屏」中填写主力机序列号"
                    )
                } else {
                    err
                };
                poll_toasts.show_keyed("启动投屏失败", &body, "error", 5200, 2, "scrcpy_state", false, false, false);
            }

            // 1.65 记住各设备 scrcpy 窗口位置（移动后自动写入 ScrcpyWindowPositions）
            capture_scrcpy_positions(&mut scrcpy_ctrl, &poll_cfg, &poll_base_dir);

            // 1.66 投屏三态托盘图标：未投屏蓝 / 投屏中且可见黄 / 投屏中且隐藏红（每 250ms 同步，外部启动/关闭也联动）
            app_tray.set_scrcpy_state(scrcpy_ctrl.tray_state());

            // 1.7 后台异步刷新 `adb devices -l` → 托盘「投屏指定设备 ▸」动态列表（不阻塞 UI）
            adb_ticks = adb_ticks.wrapping_add(1);
            if adb_rx.is_none() && adb_ticks >= adb_next_refresh {
                // 托盘设备列表低频刷新即可；避免每 2 秒拉起一次 adb.exe 造成 CPU/内存抖动。
                adb_next_refresh = adb_ticks.wrapping_add(40);
                let cfg_snapshot = poll_cfg.borrow().clone();
                let base = poll_base_dir.clone();
                let (tx, rx) = mpsc::channel::<Vec<AdbDevice>>();
                let spawned = std::thread::Builder::new()
                    .name("adb-devices".to_string())
                    .spawn(move || {
                        let devices = scrcpy::list_adb_devices_with(
                            &cfg_snapshot.adb_path,
                            &cfg_snapshot.scrcpy_exe_path,
                            &base,
                            &cfg_snapshot.scrcpy_serial,
                        );
                        let _ = tx.send(devices);
                    });
                if spawned.is_ok() {
                    adb_rx = Some(rx);
                }
            }
            if let Some(rx) = adb_rx.as_ref() {
                if let Ok(devices) = rx.try_recv() {
                    app_tray.set_adb_devices(&devices);
                    adb_rx = None;
                }
            }

            // 2. 全局热键 → scrcpy 秒显秒隐（托盘图标联动）
            if let Some(hotkey) = hotkey_opt.as_ref() {
                let count = hotkey.drain_toggles();
                for _ in 0..count {
                    let cfg_now = poll_cfg.borrow();
                    apply_scrcpy_toggle(
                        &mut scrcpy_ctrl,
                        &mut app_tray,
                        &poll_toasts,
                        &poll_base_dir,
                        &cfg_now,
                    );
                }
            }

            // 3. 剪贴板更新事件
            if let Some(clipboard) = clipboard_opt.as_mut() {
                for text in clipboard.drain() {
                    let suppressed = match poll_self_copied.borrow_mut().take() {
                        Some(pending) => clipboard_watch::is_same_text(&pending, &text),
                        None => false,
                    };
                    if suppressed {
                        continue;
                    }
                    let (
                        preview,
                        sound_enabled,
                        sound_preset,
                        sound_file,
                        display_ms,
                        paused,
                        kde_clipboard_sync,
                    ) = {
                        let cfg_now = poll_cfg.borrow();
                        (
                            preview_text(&text, 120),
                            cfg_now.clip_sound_enabled && !cfg_now.mute_notification_sounds,
                            cfg_now.clip_sound_preset_id(),
                            cfg_now.notif_sound_file.clone(),
                            cfg_now.clip_display_ms,
                            cfg_now.pause_clipboard_notifications,
                            cfg_now.kde_builtin_enabled && cfg_now.kde_builtin_clipboard_sync,
                        )
                    };
                    if kde_clipboard_sync {
                        if let Some(svc) = poll_kde_builtin.borrow().as_ref() {
                            if svc.has_connection() {
                                let _ = svc.send_clipboard(&text);
                            }
                        }
                    }
                    if paused {
                        continue;
                    }
                    poll_history.borrow_mut().push_with(
                        "clip",
                        "剪贴板",
                        "剪贴板已更新",
                        &preview,
                        &text,
                        None,
                    );
                    refresh_open_history(&poll_history_window, &poll_history, &poll_history_view);
                    if sound_enabled {
                        play_alert_preset(&sound_preset, &sound_file, &poll_base_dir);
                    }
                    poll_toasts.show_actionable(
                        "剪贴板已更新",
                        &preview,
                        "剪贴板",
                        display_ms,
                            ToastPayload {
                            kind: "clip".to_string(),
                            target_path: None,
                            full_text: Some(text.clone()),
                            source: "剪贴板".to_string(),
                            ..Default::default()
                        },
                    );
                }
            }

            // 4. WinRT 系统通知事件（持续轮询 + 权限/错误状态提示）
            for msg in poll_notif_handle.drain() {
                match msg {
                    NotifMsg::Event(ev) => {
                        // 手机/系统通知卡片不再压成 200 字或 2 行，尽量完整展示正文
                        let preview = preview_text(&ev.body, 2000);
                        let full_text = if ev.body.trim().is_empty() {
                            ev.title.clone()
                        } else {
                            ev.body.clone()
                        };
                        let known_source = AppConfig::source_rule_key(&ev.app).is_some();
                        let (sound_enabled, sound_preset, sound_file, display_ms, paused) = {
                            let cfg_now = poll_cfg.borrow();
                            let rule = cfg_now.resolve_app_source_notify_rule(&ev.app);
                            (
                                rule.sound_enabled && !cfg_now.mute_notification_sounds,
                                rule.sound_preset_id().to_string(),
                                cfg_now.notif_sound_file.clone(),
                                rule.display_ms.max(300),
                                if known_source {
                                    false
                                } else {
                                    cfg_now.pause_other_notifications
                                },
                            )
                        };
                        if paused {
                            continue;
                        }
                        poll_history.borrow_mut().push_with(
                            "notif",
                            &ev.app,
                            &ev.title,
                            &preview,
                            &full_text,
                            None,
                        );
                        refresh_open_history(&poll_history_window, &poll_history, &poll_history_view);
                        if sound_enabled {
                            play_alert_preset(&sound_preset, &sound_file, &poll_base_dir);
                        }
                        let body = if preview.is_empty() { &ev.app } else { &preview };
                        poll_toasts.show_actionable(
                            &ev.title,
                            body,
                            "通知",
                            display_ms,
                                ToastPayload {
                                kind: "notif".to_string(),
                                target_path: None,
                                full_text: Some(full_text.clone()),
                                source: ev.app.clone(),
                                ..Default::default()
                            },
                        );
                    }
                    NotifMsg::Access(state) => match state {
                        NotifAccessState::Allowed => {
                            notif_warned = false;
                            notif_error_shown = false;
                        }
                        NotifAccessState::Denied | NotifAccessState::Unsupported => {
                            if !notif_warned {
                                notif_warned = true;
                                let title = if state == NotifAccessState::Denied {
                                    "系统通知监听未授权"
                                } else {
                                    "系统通知监听不可用"
                                };
                                poll_toasts.show_toned(
                                    title,
                                    state.detail(),
                                    "error",
                                    4600,
                                    2,
                                );
                            }
                        }
                        NotifAccessState::Unknown => {}
                    },
                    NotifMsg::Error(err) => {
                        if !notif_error_shown {
                            notif_error_shown = true;
                            poll_toasts.show_toned("系统通知监听异常", &err, "error", 4200, 2);
                        }
                    }
                }
            }

            // 5. 文件夹新增文件通知
            if let Some(watcher) = watcher_opt.as_mut() {
                for path in watcher.drain_debounced() {
                    let name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("新文件")
                        .to_string();
                    let parent = path
                        .parent()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    let (display_ms, paused, sound_enabled, sound_preset, sound_file) = {
                        let cfg_now = poll_cfg.borrow();
                        let rule = cfg_now.folder_source_notify_rule();
                        (
                            rule.display_ms.max(300),
                            !cfg_now.watch_folders_enabled,
                            rule.sound_enabled && !cfg_now.mute_notification_sounds,
                            rule.sound_preset_id().to_string(),
                            cfg_now.notif_sound_file.clone(),
                        )
                    };
                    if paused {
                        continue;
                    }
                    poll_history.borrow_mut().push_with(
                        "folder",
                        "文件",
                        &name,
                        &parent,
                        &parent,
                        Some(path.to_string_lossy().to_string()),
                    );
                    refresh_open_history(&poll_history_window, &poll_history, &poll_history_view);
                    if sound_enabled {
                        play_alert_preset(&sound_preset, &sound_file, &poll_base_dir);
                    }
                    let path_string = path.to_string_lossy().to_string();
                    poll_toasts.show_actionable(
                        &format!("新文件：{name}"),
                        &parent,
                        "文件",
                        display_ms,
                            ToastPayload {
                            kind: "folder".to_string(),
                            target_path: Some(path_string),
                            full_text: None,
                            source: "文件".to_string(),
                            ..Default::default()
                        },
                    );
                }
            }

            // 6. 定时关机倒计时 tick（更新胶囊文字、最后 60 秒提醒、同步托盘菜单倒计时）
            {
                let notif_ms = poll_cfg.borrow().notif_display_ms;
                let remaining = poll_shutdown.borrow_mut().tick(&poll_toasts, notif_ms);
                if remaining != last_shutdown_secs {
                    last_shutdown_secs = remaining;
                    app_tray.set_shutdown_countdown(remaining);
                }
            }

            // 7. 定期刷新 `Sunshine ▸` 服务状态文字（运行中 / 已停止 …）
            sunshine_ticks = sunshine_ticks.wrapping_add(1);
            if last_sunshine_state.is_none() || sunshine_ticks % 8 == 0 {
                let state = sunshine::query_service_state();
                if last_sunshine_state != Some(state) {
                    last_sunshine_state = Some(state);
                    app_tray.set_sunshine_state(state);
                }
            }

            // 8. 设置窗口关闭后释放引用（无预热、关闭即销毁）并重置设备懒加载状态
            if poll_settings_close.replace(false) {
                let geometry = poll_settings_window.borrow().as_ref().and_then(|win| {
                    let size = win.window().size();
                    if size.width >= 400 && size.height >= 300 {
                        Some((size.width as i32, size.height as i32))
                    } else {
                        None
                    }
                });
                if let Some(win) = poll_settings_window.borrow_mut().take() {
                    let _ = win.hide();
                    drop(win);
                }
                if let Some((w, h)) = geometry {
                    let mut cfg_now = poll_cfg.borrow_mut();
                    cfg_now.settings_window_w = Some(w);
                    cfg_now.settings_window_h = Some(h);
                    let _ = cfg_now.save(&poll_base_dir);
                }
                reset_kde_state(&poll_kde_state);
                *poll_settings_aux.borrow_mut() = SettingsAuxState::default();
                reset_syncthing_page_state(&poll_syncthing_page);
                theme::trim_working_set();
            }
        },
    );

    slint::run_event_loop_until_quit()?;
    // 主程序退出时清理定时关机倒计时 / 悬浮胶囊，并优雅关闭由本程序拉起的 syncthing.exe
    shutdown_main.borrow_mut().cleanup();
    syncthing_main.borrow_mut().shutdown();
    let _ = std::fs::remove_file(kde_send_port_path(&base_dir));
    Ok(())
}

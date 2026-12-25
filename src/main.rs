#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard_watch;
mod config;
mod folder_watch;
mod history;
mod msg_window;
mod notif_watch;
mod scrcpy;
mod send_to_phone;
mod settings;
mod shutdown;
mod sunshine;
mod syncthing;
mod system_font;
mod theme;
mod theme_presets;
mod toast;
mod tray;

use clipboard_watch::ClipboardWatchHandle;
use config::AppConfig;
use folder_watch::FolderWatchHandle;
use history::HistoryStore;
use editor_ui::EditorWindow;
use history_ui::{HistoryEntry, HistoryWindow};
use notif_watch::{NotifAccessState, NotifMsg, NotifWatchHandle};
use scrcpy::{AdbDevice, HotkeyHandle, ScrcpyController, ToggleOutcome};
use send_to_phone::KdeDevice;
use settings_ui::SettingsWindow;
use shutdown::ShutdownManager;
use slint::{
    CloseRequestResponse, ComponentHandle, ModelRc, PhysicalPosition, SharedString, Timer,
    TimerMode, VecModel,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::hash::{Hash, Hasher};
use std::time::Duration;
use sunshine::ServiceAction;
use syncthing::SyncthingManager;
use toast::{ToastManager, ToastPayload};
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
        toasts.show(
            "没有可复制的内容",
            "该条记录正文为空",
            "剪贴板",
            1800,
        );
        return;
    }
    *self_copied.borrow_mut() = Some(full_text.to_string());
    match clipboard_watch::set_clipboard_text(full_text) {
        Ok(()) => toasts.show(
            copied_title,
            &preview_text(full_text, 80),
            "剪贴板",
            1400,
        ),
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
        window.on_item_clicked(move |index| {
            let Some((_orig, kind, full_text, target_path)) =
                resolve_history_index(&view_ref, &history_ref, index)
            else {
                return;
            };
            if kind == "folder" {
                if target_path.trim().is_empty() {
                    toasts.show("文件定位失败", "该条记录缺少目标路径", "文件", 2000);
                } else {
                    reveal_in_explorer(&target_path);
                }
                return;
            }
            if kind == "clip" {
                *editor_request.borrow_mut() = Some(full_text);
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
        }
        Err(err) => {
            drop(st);
            window.set_kde_device_labels(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            window.set_kde_device_index(-1);
            window.set_kde_loading(false);
            window.set_kde_status(SharedString::from(err));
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
    let w = cfg.editor_window_w.map(|v| v.clamp(min_w, max_w)).unwrap_or(default_w);
    let h = cfg.editor_window_h.map(|v| v.clamp(min_h, max_h)).unwrap_or(default_h);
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
    window.window().set_position(PhysicalPosition::new(-32000, -32000));
    if window.show().is_ok() {
        let _ = window.hide();
    }
    let mut guard = slot.borrow_mut();
    if guard.is_none() {
        *guard = Some(window);
    } else {
        let _ = toasts;
    }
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

/// 原生 Windows 文件夹选择框（IFileOpenDialog + FOS_PICKFOLDERS）
#[cfg(windows)]
fn pick_folder_dialog() -> Option<String> {
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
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
    use windows::core::w;
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
    };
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
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileSaveDialog, IFileSaveDialog, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, SIGDN_FILESYSPATH,
    };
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

/// 用系统默认程序打开文件（无控制台黑框）
#[cfg(windows)]
fn open_path_with_default(path: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = HSTRING::from(path);
    unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &wide,
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(not(windows))]
fn open_path_with_default(_path: &str) {}

#[cfg(windows)]
fn open_notification_settings() {
    use windows::core::w;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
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
    let max_w = (work.right - work.left).max(1);
    let max_h = (work.bottom - work.top).max(1);
    let min_w = ((580.0 * scale).round() as i32).clamp(1, max_w);
    let min_h = ((480.0 * scale).round() as i32).clamp(1, max_h);
    let default_w = ((640.0 * scale).round() as i32).clamp(min_w.min(max_w), max_w);
    let default_h = ((560.0 * scale).round() as i32).clamp(min_h.min(max_h), max_h);
    let w = cfg.settings_window_w.map(|v| v.clamp(min_w, max_w)).unwrap_or(default_w);
    let h = cfg.settings_window_h.map(|v| v.clamp(min_h, max_h)).unwrap_or(default_h);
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

/// 按需创建设置窗口（仅点击托盘「设置」时调用）；关闭后由 poll_timer 释放引用。
#[allow(clippy::too_many_arguments)]
fn open_settings_window(
    slot: &Rc<RefCell<Option<SettingsWindow>>>,
    close_flag: &Rc<Cell<bool>>,
    action: &Rc<Cell<SettingsAction>>,
    kde_state: &Rc<RefCell<KdeDeviceState>>,
    aux: &Rc<RefCell<SettingsAuxState>>,
    cfg: &Rc<RefCell<AppConfig>>,
    toasts: &Rc<ToastManager>,
    notif_handle: &Rc<NotifWatchHandle>,
    base_dir: &Path,
) {
    let mut guard = slot.borrow_mut();
    close_flag.set(false);
    if let Some(window) = guard.as_ref() {
        if let Err(err) = window.show() {
            drop(guard);
            toasts.show_toned("设置窗口打开失败", &format!("无法显示设置窗口：{err}"), "error", 3600, 2);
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
        settings::apply_runtime_status(window, &snap, &notif_handle.status_text(), notif_handle.status_code());
        trigger_adb_refresh(window, aux);
        return;
    }
    let window = match SettingsWindow::new() {
        Ok(window) => window,
        Err(err) => {
            drop(guard);
            toasts.show_toned("设置窗口创建失败", &format!("无法创建设置窗口：{err}"), "error", 3600, 2);
            return;
        }
    };
    theme::apply_to_settings(&window, &theme::snapshot());
    let startup_cfg = cfg.borrow().clone();
    settings::populate_window(&window, &startup_cfg, tray::autostart_enabled());
    settings::apply_runtime_status(&window, &startup_cfg, &notif_handle.status_text(), notif_handle.status_code());
    reset_kde_state(kde_state);
    trigger_adb_refresh(&window, aux);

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
                toasts.show_toned("保存字体设置失败", &format!("写入 md3_config.json 失败：{err}"), "error", 3600, 2);
            } else {
                drop(c);
                toasts.show_toned(
                    "系统字体设置已保存",
                    if enabled { "重启应用后生效" } else { "重启应用后恢复默认字体" },
                    "设置",
                    2200,
                    0,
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

    // 切换到 KDE Connect 标签页时才异步懒加载设备
    {
        let kde_state = Rc::clone(kde_state);
        let weak = weak.clone();
        window.on_tab_changed(move |idx| {
            if idx == 4 {
                let cli = weak
                    .upgrade()
                    .map(|w| w.get_kdeconnect_cli_path().to_string())
                    .unwrap_or_default();
                start_kde_load(&kde_state, &weak, false, cli);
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
            if current.lines().any(|line| line.trim().eq_ignore_ascii_case(path.trim())) {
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
                st.adb_devices.get(idx.max(0) as usize).map(|d| d.serial.clone())
            };
            if let (Some(serial), Some(win)) = (serial, weak.upgrade()) {
                win.set_primary_serial(SharedString::from(serial));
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
        toasts.show_toned("设置窗口打开失败", &format!("无法显示设置窗口：{err}"), "error", 3600, 2);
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

    history.borrow_mut().set_max_items(new_cfg.history_max_items);
    toasts.update_settings(settings::toast_settings_from_config(&new_cfg));
    syncthing.borrow_mut().set_paths(
        new_cfg.syncthing_exe_path.clone(),
        new_cfg.syncthing_web_url.clone(),
    );
    // WinRT 监听应用列表即时生效
    notif_handle.set_watched_apps(new_cfg.watched_apps.clone());
    // 文件夹监控热更新：开关/包含子目录/监控目录保存后立即重建 watcher
    rebuild_folder_watcher(watcher, &new_cfg);
    *cfg.borrow_mut() = new_cfg.clone();
    settings::apply_runtime_status(window, &new_cfg, &notif_handle.status_text(), notif_handle.status_code());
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
    app_tray.set_scrcpy_hidden(scrcpy_ctrl.is_hidden());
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
    app_tray.set_scrcpy_hidden(scrcpy_ctrl.is_hidden());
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
    use windows::core::HSTRING;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_OK;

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
            let ok = unsafe {
                PlaySoundW(&wide, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT)
            };
            if ok.as_bool() {
                return;
            }
        }
    }
    let _ = unsafe { MessageBeep(MB_OK) };
}

#[cfg(not(windows))]
fn play_alert_sound(_sound_file: &str, _base_dir: &std::path::Path) {}

// ───────────────────────── 通知 / 发送动画预览（托盘与设置页统一） ─────────────────────────

fn preview_other_notification(toasts: &Rc<ToastManager>, base_dir: &Path, cfg: &AppConfig) {
    if cfg.notif_sound_enabled && !cfg.mute_notification_sounds {
        play_alert_sound(&cfg.notif_sound_file, base_dir);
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
    let sound_enabled = cfg.send_sound_enabled && !cfg.mute_notification_sounds;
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
            play_alert_sound(&sound_file, &base2);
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
    Some(
        files
            .into_iter()
            .filter(|f| !f.trim().is_empty())
            .collect(),
    )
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
    let toasts = Rc::new(ToastManager::new(settings::toast_settings_from_config(&cfg)));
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
                toasts_err.show_toned("发送到手机失败", &err_msg, "error", hold.saturating_sub(300), 2);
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
    let sound_enabled = cfg.send_sound_enabled && !cfg.mute_notification_sounds;
    let sound_file = cfg.notif_sound_file.clone();
    let label_poll = label.clone();
    let key_poll = key.clone();
    let base_poll = base_dir.clone();
    let files_spawn = files.clone();
    let cfg_spawn = cfg.clone();
    let summary_poll = summary.clone();
    poll.start(
        TimerMode::Repeated,
        Duration::from_millis(30),
        move || {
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
                        play_alert_sound(&sound_file, &base_poll);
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
        },
    );

    let _ = slint::run_event_loop_until_quit();
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 在创建任何按需窗口/CLI 发卡窗口之前先选定 Slint 后端，避免事件循环启动前 Component::new 失败静默丢卡片
    let _ = slint::BackendSelector::new().select();
    // 启动时创建隐藏的 WS_POPUP owner 窗口（Toast / 关机胶囊永不进入任务栏与 Alt+Tab）
    theme::init_overlay_owner();
    let base_dir = app_base_dir();
    let initial_cfg = AppConfig::load_or_default(&base_dir);
    // 系统字体解析只在启动阶段执行一次并缓存；关闭时保持 Slint 原始默认字体
    let _ = system_font::initialize(initial_cfg.follow_system_font, &base_dir);
    // MD3E 全局主题预设与深浅模式偏好（默认云海蓝 + 跟随系统）
    theme::initialize(&initial_cfg.theme_mode, &initial_cfg.theme_preset);

    // 命令行模式：md3-notify.exe --send <file>（右键「发送到手机」快捷方式无黑框调用）
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(files) = parse_send_mode_args(&cli_args) {
        return run_send_cli_mode(&base_dir, initial_cfg, files);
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
    let toasts = Rc::new(ToastManager::new(settings::toast_settings_from_config(&startup)));

    let mut app_tray = tray::build_tray(&startup)?;
    app_tray.set_sunshine_state(sunshine::query_service_state());

    // 启动提示（不预热历史 / 设置窗口）
    toasts.show(
        "MD3 Notify (Rust)",
        &format!("v{} 已启动 · 历史上限{}条（无预热）", env!("CARGO_PKG_VERSION"), startup.history_max_items),
        "就绪",
        startup.clip_display_ms.max(1500),
    );

    // 文件夹监控（ReadDirectoryChangesW）
    let mut watcher_opt = if startup.watch_folders_enabled {
        FolderWatchHandle::start(&startup.watch_folders, startup.watch_folders_include_subdirs)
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
    if startup.auto_start_syncthing {
        if let Err(err) = syncthing.borrow_mut().start() {
            toasts.show_toned("Syncthing 自动启动失败", &err, "error", 4200, 2);
        }
    }
    let syncthing_main = Rc::clone(&syncthing);

    // 按需历史窗口（首次点击托盘「通知历史」才创建）
    let history_window: Rc<RefCell<Option<HistoryWindow>>> = Rc::new(RefCell::new(None));
    let history_view: Rc<RefCell<HistoryViewState>> = Rc::new(RefCell::new(HistoryViewState::default()));
    let history_close = Rc::new(Cell::new(false));
    let self_copied: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    // 按需设置窗口（首次点击托盘「设置」才创建，关闭后销毁；KDE 设备列表再延迟到切页加载）
    let settings_window: Rc<RefCell<Option<SettingsWindow>>> = Rc::new(RefCell::new(None));
    let settings_close = Rc::new(Cell::new(false));
    let settings_action = Rc::new(Cell::new(SettingsAction::None));
    let kde_state: Rc<RefCell<KdeDeviceState>> = Rc::new(RefCell::new(KdeDeviceState::default()));
    let settings_aux: Rc<RefCell<SettingsAuxState>> = Rc::new(RefCell::new(SettingsAuxState::default()));

    // 按需剪贴板编辑窗口（首次点击剪贴板卡片/历史剪贴板条目时创建，关闭即销毁）
    let editor_window: Rc<RefCell<Option<EditorWindow>>> = Rc::new(RefCell::new(None));
    let editor_close = Rc::new(Cell::new(false));
    let editor_action = Rc::new(Cell::new(EditorAction::None));
    let editor_request: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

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
    let poll_settings_aux = Rc::clone(&settings_aux);
    let poll_notif_handle = Rc::clone(&notif_handle);
    let poll_editor_window = Rc::clone(&editor_window);
    let poll_editor_close = Rc::clone(&editor_close);
    let poll_editor_action = Rc::clone(&editor_action);
    let poll_editor_request = Rc::clone(&editor_request);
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

    poll_timer.start(
        TimerMode::Repeated,
        Duration::from_millis(250),
        move || {
            // 0. 系统深浅主题 / 阴影 / 设置页主题预设变化热更新（每2秒检查系统主题；设置页修改立即触发）
            theme_ticks = theme_ticks.wrapping_add(1);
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
                                app_tray.sync_from_config(&new_cfg);
                                adb_next_refresh = 0;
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

            // 0.2 KDE 设备懒加载结果轮询（只在设置窗口存在时）
            {
                let guard = poll_settings_window.borrow();
                if let Some(win) = guard.as_ref() {
                    poll_kde_load(&poll_kde_state, Some(win));
                }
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
                        &poll_cfg,
                        &poll_toasts,
                        &poll_notif_handle,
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
                            &format!("将在{}后关机，可拖动悬浮胶囊或取消", shutdown::format_clock(secs)),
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
                match action.kind.as_str() {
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
                        let only_copy = poll_cfg
                            .borrow()
                            .clip_click_action
                            .eq_ignore_ascii_case("copy");
                        if let Some(full) = action.full_text.as_deref() {
                            if only_copy {
                                copy_history_text(
                                    full,
                                    "已复制到剪贴板",
                                    &poll_self_copied,
                                    &poll_toasts,
                                );
                            } else {
                                // 点击剪贴板通知卡片：打开独立编辑窗口（保存并复制）
                                *poll_editor_request.borrow_mut() = Some(full.to_string());
                            }
                        }
                    }
                    "notif" => {
                        let source = action.source.trim();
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
                            app_tray.set_scrcpy_hidden(scrcpy_ctrl.is_hidden());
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

            // 1.7 后台异步刷新 `adb devices -l` → 托盘「投屏指定设备 ▸」动态列表（不阻塞 UI）
            adb_ticks = adb_ticks.wrapping_add(1);
            if adb_rx.is_none() && adb_ticks >= adb_next_refresh {
                adb_next_refresh = adb_ticks.wrapping_add(8);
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
                    let (preview, sound_enabled, sound_file, display_ms, paused) = {
                        let cfg_now = poll_cfg.borrow();
                        (
                            preview_text(&text, 120),
                            cfg_now.clip_sound_enabled && !cfg_now.mute_notification_sounds,
                            cfg_now.notif_sound_file.clone(),
                            cfg_now.clip_display_ms,
                            cfg_now.pause_clipboard_notifications,
                        )
                    };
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
                        play_alert_sound(&sound_file, &poll_base_dir);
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
                        },
                    );
                }
            }

            // 4. WinRT 系统通知事件（持续轮询 + 权限/错误状态提示）
            for msg in poll_notif_handle.drain() {
                match msg {
                    NotifMsg::Event(ev) => {
                        let preview = preview_text(&ev.body, 200);
                        let full_text = if ev.body.trim().is_empty() {
                            ev.title.clone()
                        } else {
                            ev.body.clone()
                        };
                        let (sound_enabled, sound_file, display_ms, paused) = {
                            let cfg_now = poll_cfg.borrow();
                            (
                                cfg_now.notif_sound_enabled && !cfg_now.mute_notification_sounds,
                                cfg_now.notif_sound_file.clone(),
                                cfg_now.notif_display_ms,
                                cfg_now.pause_other_notifications,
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
                            play_alert_sound(&sound_file, &poll_base_dir);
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
                    let (display_ms, paused) = {
                        let cfg_now = poll_cfg.borrow();
                        (
                            cfg_now.clip_display_ms.max(1800),
                            cfg_now.pause_other_notifications,
                        )
                    };
                    if paused {
                        continue;
                    }
                    poll_history.borrow_mut().push(
                        "folder",
                        &name,
                        &parent,
                        Some(path.to_string_lossy().to_string()),
                    );
                    refresh_open_history(&poll_history_window, &poll_history, &poll_history_view);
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
                theme::trim_working_set();
            }
        },
    );

    slint::run_event_loop_until_quit()?;
    // 主程序退出时清理定时关机倒计时 / 悬浮胶囊，并优雅关闭由本程序拉起的 syncthing.exe
    shutdown_main.borrow_mut().cleanup();
    syncthing_main.borrow_mut().shutdown();
    Ok(())
}

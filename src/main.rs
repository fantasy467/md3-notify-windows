#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard_watch;
mod config;
mod folder_watch;
mod history;
mod msg_window;
mod notif_watch;
mod scrcpy;
mod sunshine;
mod syncthing;
mod toast;
mod tray;

use clipboard_watch::ClipboardWatchHandle;
use config::AppConfig;
use folder_watch::FolderWatchHandle;
use history::HistoryStore;
use notif_watch::NotifWatchHandle;
use scrcpy::{HotkeyHandle, ScrcpyController, ToggleOutcome};
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use sunshine::ServiceAction;
use syncthing::SyncthingManager;
use toast::{ToastManager, ToastSettings};
use history_ui::{HistoryEntry, HistoryWindow};
use tray_icon::menu::MenuEvent;

mod toast_ui {
    include!(concat!(env!("OUT_DIR"), "/toast_ui.rs"));
}

mod history_ui {
    include!(concat!(env!("OUT_DIR"), "/history_ui.rs"));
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
        "clip" => ("剪贴板", "点击复制"),
        "notif" => ("通知", "点击复制"),
        "folder" => ("文件", "定位文件"),
        _ => ("通知", "点击复制"),
    }
}

fn history_entries(history: &HistoryStore) -> Vec<HistoryEntry> {
    history
        .items()
        .iter()
        .map(|item| {
            let (kind_label, action_hint) = kind_display(&item.kind);
            let mut meta = item.time.clone();
            if !item.source.trim().is_empty() {
                meta.push_str(" · ");
                meta.push_str(item.source.trim());
            }
            let summary_src = if item.body.trim().is_empty() {
                &item.full
            } else {
                &item.body
            };
            HistoryEntry {
                kind: kind_label.into(),
                meta: meta.into(),
                title: item.title.clone().into(),
                summary: preview_text(summary_src, 140).into(),
                action_hint: action_hint.into(),
            }
        })
        .collect()
}

fn refresh_history_window(window: &HistoryWindow, history: &HistoryStore) {
    let entries = history_entries(history);
    window.set_items(ModelRc::new(VecModel::from(entries)));
}

fn refresh_open_history(
    slot: &Rc<RefCell<Option<HistoryWindow>>>,
    history: &Rc<RefCell<HistoryStore>>,
) {
    if let Some(window) = slot.borrow().as_ref() {
        refresh_history_window(window, &history.borrow());
    }
}

fn reveal_in_explorer(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let cleaned = path.replace('"', "");
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{cleaned}\""))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

/// 按需创建 / 复用历史窗口；关闭时只打标记，由 poll_timer 释放窗口引用（保持低内存、无启动预热）
fn open_history_window(
    slot: &Rc<RefCell<Option<HistoryWindow>>>,
    history: &Rc<RefCell<HistoryStore>>,
    self_copied: &Rc<RefCell<Option<String>>>,
    close_flag: &Rc<Cell<bool>>,
    toasts: &Rc<ToastManager>,
) {
    let mut guard = slot.borrow_mut();
    if let Some(window) = guard.as_ref() {
        refresh_history_window(window, &history.borrow());
        let _ = window.show();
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
    refresh_history_window(&window, &history.borrow());

    // 点击条目：剪贴板 / 通知条目复制正文，文件条目用 explorer.exe /select 定位
    {
        let history_ref = Rc::clone(history);
        let self_copied = Rc::clone(self_copied);
        let toasts = Rc::clone(toasts);
        window.on_item_clicked(move |index| {
            if index < 0 {
                return;
            }
            let (kind, full_text, target_path) = {
                let store = history_ref.borrow();
                let Some(item) = store.items().get(index as usize) else {
                    return;
                };
                let full = if item.full.trim().is_empty() {
                    item.body.clone()
                } else {
                    item.full.clone()
                };
                (item.kind.clone(), full, item.target_path.clone())
            };
            if kind == "folder" {
                if let Some(path) = target_path {
                    reveal_in_explorer(&path);
                }
                return;
            }
            if full_text.trim().is_empty() {
                return;
            }
            *self_copied.borrow_mut() = Some(full_text.clone());
            match clipboard_watch::set_clipboard_text(&full_text) {
                Ok(()) => {
                    toasts.show("已复制到剪贴板", &preview_text(&full_text, 80), "剪贴板", 1400)
                }
                Err(err) => {
                    *self_copied.borrow_mut() = None;
                    toasts.show("复制失败", &err, "剪贴板", 2200);
                }
            }
        });
    }

    // 窗口内关闭按钮
    {
        let close_flag = Rc::clone(close_flag);
        let weak = window.as_weak();
        window.on_closed(move || {
            close_flag.set(true);
            if let Some(win) = weak.upgrade() {
                let _ = win.hide();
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
    *guard = Some(window);
}

fn apply_scrcpy_toggle(
    scrcpy_ctrl: &mut ScrcpyController,
    app_tray: &mut tray::AppTray,
    toasts: &ToastManager,
) {
    let outcome = scrcpy_ctrl.toggle();
    app_tray.set_scrcpy_hidden(scrcpy_ctrl.is_hidden());
    match outcome {
        ToggleOutcome::Hidden => {
            toasts.show("投屏已隐藏", "不断开投屏 · 热键或托盘可秒显", "投屏", 1300)
        }
        ToggleOutcome::Shown => toasts.show("投屏已显示", "已恢复到前台", "投屏", 1100),
        ToggleOutcome::NotFound => {
            toasts.show("未找到 scrcpy 窗口", "请先连接手机并启动投屏", "投屏", 2000)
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base_dir = app_base_dir();
    let cfg = AppConfig::load_or_default(&base_dir);
    let history = Rc::new(RefCell::new(HistoryStore::new(
        &base_dir,
        cfg.history_max_items,
    )));

    // 通知卡片栈：sonner 式层叠 + floating-ui 式贴边钳制（纯 Slint 窗口，无 WebView）
    let toasts = Rc::new(ToastManager::new(ToastSettings {
        card_position: cfg.card_position.clone(),
        top_offset_px: cfg.top_offset_px,
        edge_offset_px: cfg.edge_offset_px,
        toast_gap_px: cfg.toast_gap_px,
        corner_radius: cfg.corner_radius,
        max_stacked_toasts: cfg.max_stacked_toasts,
    }));

    let mut app_tray = tray::build_tray()?;
    app_tray.set_sunshine_state(sunshine::query_service_state());

    // 启动提示（不预热历史窗口）
    toasts.show(
        "MD3 Notify (Rust)",
        &format!(
            "已启动 · 历史上限{}条（无预热）",
            cfg.history_max_items
        ),
        "就绪",
        cfg.clip_display_ms.max(1500),
    );

    // 文件夹监控（ReadDirectoryChangesW）
    let mut watcher_opt = if cfg.watch_folders_enabled {
        FolderWatchHandle::start(&cfg.watch_folders, cfg.watch_folders_include_subdirs)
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
    let hotkey_opt = match HotkeyHandle::start(&cfg.toggle_hotkey) {
        Ok(handle) => Some(handle),
        Err(err) => {
            toasts.show("全局热键未注册", &err, "热键", 2600);
            None
        }
    };

    // WinRT 通知监听（后台线程 → channel → 主线程 poll_timer）
    let notif_handle = NotifWatchHandle::start(cfg.watched_apps.clone());

    // Syncthing 轻量化托管（静默拉起/关闭本地现有 syncthing.exe）
    let syncthing = Rc::new(RefCell::new(SyncthingManager::new(
        base_dir.clone(),
        cfg.syncthing_exe_path.clone(),
        cfg.syncthing_web_url.clone(),
    )));
    if cfg.auto_start_syncthing {
        if let Err(err) = syncthing.borrow_mut().start() {
            toasts.show("Syncthing 自动启动失败", &err, "Syncthing", 2800);
        }
    }
    let syncthing_main = Rc::clone(&syncthing);

    // 按需历史窗口（首次点击托盘「通知历史」才创建）
    let history_window: Rc<RefCell<Option<HistoryWindow>>> = Rc::new(RefCell::new(None));
    let history_close = Rc::new(Cell::new(false));
    let self_copied: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    let mut scrcpy_ctrl = ScrcpyController::new();

    let open_cfg_id = app_tray.open_config.id().clone();
    let open_hist_id = app_tray.open_history.id().clone();
    let toggle_id = app_tray.toggle_scrcpy.id().clone();
    let syncthing_toggle_id = app_tray.syncthing_toggle.id().clone();
    let syncthing_console_id = app_tray.syncthing_console.id().clone();
    let sunshine_console_id = app_tray.sunshine_console.id().clone();
    let sunshine_start_id = app_tray.sunshine_start.id().clone();
    let sunshine_stop_id = app_tray.sunshine_stop.id().clone();
    let sunshine_restart_id = app_tray.sunshine_restart.id().clone();
    let quit_id = app_tray.quit.id().clone();
    let cfg_path = AppConfig::config_path(&base_dir);

    let poll_timer = Timer::default();
    let poll_history = Rc::clone(&history);
    let poll_history_window = Rc::clone(&history_window);
    let poll_history_close = Rc::clone(&history_close);
    let poll_self_copied = Rc::clone(&self_copied);
    let poll_toasts = Rc::clone(&toasts);
    let mut sunshine_ticks: u32 = 0;
    let mut last_sunshine_state: Option<sunshine::ServiceState> = None;

    poll_timer.start(
        TimerMode::Repeated,
        Duration::from_millis(250),
        move || {
            // 0. 历史窗口关闭后释放引用（无预热、关闭即销毁）
            if poll_history_close.replace(false) {
                if let Some(win) = poll_history_window.borrow_mut().take() {
                    let _ = win.hide();
                    drop(win);
                }
            }

            // 1. 处理托盘菜单事件
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == quit_id {
                    syncthing.borrow_mut().shutdown();
                    let _ = slint::quit_event_loop();
                    continue;
                } else if ev.id == open_cfg_id {
                    let _ = std::process::Command::new("notepad.exe").arg(&cfg_path).spawn();
                } else if ev.id == open_hist_id {
                    open_history_window(
                        &poll_history_window,
                        &poll_history,
                        &poll_self_copied,
                        &poll_history_close,
                        &poll_toasts,
                    );
                } else if ev.id == toggle_id {
                    apply_scrcpy_toggle(&mut scrcpy_ctrl, &mut app_tray, &poll_toasts);
                } else if ev.id == syncthing_toggle_id {
                    match syncthing.borrow_mut().toggle() {
                        Ok(true) => poll_toasts.show(
                            "Syncthing 已启动",
                            "已静默拉起本地 syncthing.exe（--no-browser --no-console）",
                            "Syncthing",
                            1800,
                        ),
                        Ok(false) => poll_toasts.show(
                            "Syncthing 已停止",
                            "已关闭由本程序拉起的 syncthing.exe",
                            "Syncthing",
                            1800,
                        ),
                        Err(err) => poll_toasts.show("Syncthing", &err, "Syncthing", 2800),
                    }
                } else if ev.id == syncthing_console_id {
                    let web_url = syncthing.borrow().web_url().to_string();
                    if let Err(err) = syncthing::open_web_console(&web_url) {
                        poll_toasts.show(
                            "Syncthing 控制台",
                            &format!("打开失败：{err}"),
                            "Syncthing",
                            2400,
                        );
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
                }
            }

            // 2. 全局热键 → scrcpy 秒显秒隐（托盘图标联动）
            if let Some(hotkey) = hotkey_opt.as_ref() {
                let count = hotkey.drain_toggles();
                for _ in 0..count {
                    apply_scrcpy_toggle(&mut scrcpy_ctrl, &mut app_tray, &poll_toasts);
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
                    let preview = preview_text(&text, 120);
                    poll_history.borrow_mut().push_with(
                        "clip",
                        "剪贴板",
                        "剪贴板已更新",
                        &preview,
                        &text,
                        None,
                    );
                    refresh_open_history(&poll_history_window, &poll_history);
                    if cfg.clip_sound_enabled {
                        play_alert_sound(&cfg.notif_sound_file, &base_dir);
                    }
                    poll_toasts.show("剪贴板已更新", &preview, "剪贴板", cfg.clip_display_ms);
                }
            }

            // 4. WinRT 系统通知事件
            for ev in notif_handle.drain() {
                let preview = preview_text(&ev.body, 200);
                let full_text = if ev.body.trim().is_empty() {
                    ev.title.clone()
                } else {
                    ev.body.clone()
                };
                poll_history.borrow_mut().push_with(
                    "notif",
                    &ev.app,
                    &ev.title,
                    &preview,
                    &full_text,
                    None,
                );
                refresh_open_history(&poll_history_window, &poll_history);
                if cfg.notif_sound_enabled {
                    play_alert_sound(&cfg.notif_sound_file, &base_dir);
                }
                let body = if preview.is_empty() { &ev.app } else { &preview };
                poll_toasts.show(&ev.title, body, "通知", cfg.notif_display_ms);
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
                    poll_history.borrow_mut().push(
                        "folder",
                        &name,
                        &parent,
                        Some(path.to_string_lossy().to_string()),
                    );
                    refresh_open_history(&poll_history_window, &poll_history);
                    poll_toasts.show(
                        &format!("新文件：{name}"),
                        &parent,
                        "文件",
                        cfg.clip_display_ms.max(1800),
                    );
                }
            }

            // 6. 定期刷新 `Sunshine ▸` 服务状态文字（运行中 / 已停止 …）
            sunshine_ticks = sunshine_ticks.wrapping_add(1);
            if last_sunshine_state.is_none() || sunshine_ticks % 8 == 0 {
                let state = sunshine::query_service_state();
                if last_sunshine_state != Some(state) {
                    last_sunshine_state = Some(state);
                    app_tray.set_sunshine_state(state);
                }
            }
        },
    );

    slint::run_event_loop_until_quit()?;
    // 主程序退出时优雅关闭由本程序拉起的 syncthing.exe
    syncthing_main.borrow_mut().shutdown();
    Ok(())
}
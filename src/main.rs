#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod folder_watch;
mod history;
mod sunshine;
mod tray;

use config::AppConfig;
use folder_watch::FolderWatchHandle;
use history::HistoryStore;
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use sunshine::ServiceAction;
use tray_icon::menu::MenuEvent;

slint::include_modules!();

fn app_base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn show_toast(toast: &ToastWindow, title: &str, body: &str, badge: &str, radius: i32) {
    toast.set_toast_title(title.into());
    toast.set_toast_body(body.into());
    toast.set_badge_text(badge.into());
    toast.set_card_radius(radius as f32);
    let _ = toast.show();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base_dir = app_base_dir();
    let cfg = AppConfig::load_or_default(&base_dir);
    let history = Rc::new(RefCell::new(HistoryStore::new(&base_dir, cfg.history_max_items)));

    let app_tray = tray::build_tray()?;
    let toast = ToastWindow::new()?;
    let toast_weak = toast.as_weak();

    toast.on_dismissed(move || {
        if let Some(win) = toast_weak.upgrade() {
            let _ = win.hide();
        }
    });

    // 点击卡片任意位置也可直接关闭
    let clicked_weak = toast.as_weak();
    toast.on_clicked(move || {
        if let Some(win) = clicked_weak.upgrade() {
            let _ = win.hide();
        }
    });

    // 启动提示（不预热历史窗口）
    show_toast(
        &toast,
        "MD3 Notify (Rust)",
        &format!("已启动 · 历史上限 {} 条（无预热）", cfg.history_max_items),
        "就绪",
        cfg.corner_radius,
    );

    let hide_timer = Timer::default();
    let hide_weak = toast.as_weak();
    hide_timer.start(
        TimerMode::SingleShot,
        Duration::from_millis(cfg.clip_display_ms.max(1500)),
        move || {
            if let Some(win) = hide_weak.upgrade() {
                let _ = win.hide();
            }
        },
    );

    // 文件夹监控（ReadDirectoryChangesW）
    let mut watcher_opt = if cfg.watch_folders_enabled {
        FolderWatchHandle::start(&cfg.watch_folders, cfg.watch_folders_include_subdirs)
            .ok()
            .flatten()
    } else {
        None
    };

    let poll_timer = Timer::default();
    let poll_weak = toast.as_weak();
    let history_ref = Rc::clone(&history);
    let radius = cfg.corner_radius;
    let open_cfg_id = app_tray.open_config.id().clone();
    let open_hist_id = app_tray.open_history.id().clone();
    let toggle_id = app_tray.toggle_scrcpy.id().clone();
    let sunshine_console_id = app_tray.sunshine_console.id().clone();
    let sunshine_start_id = app_tray.sunshine_start.id().clone();
    let sunshine_stop_id = app_tray.sunshine_stop.id().clone();
    let sunshine_restart_id = app_tray.sunshine_restart.id().clone();
    let quit_id = app_tray.quit.id().clone();
    let cfg_path = AppConfig::config_path(&base_dir);

    poll_timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
        // 1. 处理托盘菜单事件
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == quit_id {
                let _ = slint::quit_event_loop();
            } else if ev.id == open_cfg_id {
                let _ = std::process::Command::new("notepad.exe").arg(&cfg_path).spawn();
            } else if ev.id == open_hist_id {
                // Phase 2: 按需创建 Slint 历史记录窗口（当前 Phase 1 先弹出条数提示）
                let count = history_ref.borrow().items().len();
                if let Some(win) = poll_weak.upgrade() {
                    show_toast(
                        &win,
                        "通知历史",
                        &format!("当前已存 {} 条（按需窗口将在 Phase 2 接入）", count),
                        "历史",
                        radius,
                    );
                }
            } else if ev.id == toggle_id {
                // Phase 2: 接入 Win32 ShowWindow/SetForegroundWindow 切换 scrcpy 窗口
                if let Some(win) = poll_weak.upgrade() {
                    show_toast(&win, "投屏切换", "Phase 2 将接入 scrcpy 秒显秒隐", "投屏", radius);
                }
            } else if ev.id == sunshine_console_id {
                if let Err(err) = sunshine::open_console() {
                    if let Some(win) = poll_weak.upgrade() {
                        show_toast(
                            &win,
                            "Sunshine 控制台",
                            &format!("打开失败：{err}"),
                            "Sunshine",
                            radius,
                        );
                    }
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
                    if let Some(win) = poll_weak.upgrade() {
                        show_toast(
                            &win,
                            "Sunshine 服务",
                            &format!("{} SunshineService 失败：{err}", action.label()),
                            "Sunshine",
                            radius,
                        );
                    }
                }
            }
        }

        // 2. 处理文件夹新增文件通知
        if let Some(w) = watcher_opt.as_mut() {
            for path in w.drain_debounced() {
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
                history_ref.borrow_mut().push(
                    "folder",
                    &name,
                    &parent,
                    Some(path.to_string_lossy().to_string()),
                );
                if let Some(win) = poll_weak.upgrade() {
                    show_toast(&win, &format!("新文件：{}", name), &parent, "文件", radius);
                }
            }
        }
    });

    // 防止托盘对象提前释放
    let _keep_tray = app_tray;
    slint::run_event_loop_until_quit()?;
    Ok(())
}
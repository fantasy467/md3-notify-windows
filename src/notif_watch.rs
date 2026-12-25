//! WinRT 系统通知监听：`UserNotificationListener` 在后台线程接收通知事件，
//! 提取应用名 / 标题 / 正文后经 channel 交给主线程的 `poll_timer`。
//!
//! - 启动时先读取一次现有通知列表，把已有通知 id 记为已见（只监听之后的新通知）；
//! - 按 `WatchedApps` 做大小写不敏感的子串过滤；列表为空时不过滤；
//! - 正文超过 360 字符截断加 `...`，与 PowerShell 版行为一致。

use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone)]
pub struct NotifEvent {
    pub app: String,
    pub title: String,
    pub body: String,
}

pub struct NotifWatchHandle {
    rx: Receiver<NotifEvent>,
}

impl NotifWatchHandle {
    pub fn start(watched_apps: Vec<String>) -> Self {
        let (tx, rx) = mpsc::channel::<NotifEvent>();

        #[cfg(windows)]
        {
            let tx = std::sync::Arc::new(std::sync::Mutex::new(tx));
            let _ = std::thread::Builder::new()
                .name("notif-watch".to_string())
                .spawn(move || {
                    let _ = windows_impl::run_listener(tx, watched_apps);
                });
        }
        #[cfg(not(windows))]
        {
            let _ = (tx, watched_apps);
        }

        Self { rx }
    }

    /// 非阻塞读取后台线程投递的通知事件
    pub fn drain(&self) -> Vec<NotifEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str("...");
    out
}

fn normalize_body(raw: &str) -> String {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut result = String::with_capacity(unified.len());
    let mut newline_run = 0usize;
    for line in unified.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            newline_run += 1;
            continue;
        }
        if !result.is_empty() {
            result.push_str(if newline_run > 0 { "\n" } else { " · " });
        }
        result.push_str(trimmed);
        newline_run = 0;
    }
    truncate_chars(result.trim(), 360)
}

fn app_matches(app: &str, watched_apps: &[String]) -> bool {
    let wanted: Vec<String> = watched_apps
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if wanted.is_empty() {
        return true;
    }
    if app.trim().is_empty() {
        return false;
    }
    let lower = app.to_lowercase();
    wanted.iter().any(|w| lower.contains(w))
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    };
    use windows::UI::Notifications::{
        KnownNotificationBindings, NotificationKinds, UserNotification,
        UserNotificationChangedEventArgs, UserNotificationChangedKind,
    };
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    type EventSender = Arc<Mutex<mpsc::Sender<NotifEvent>>>;

    pub fn run_listener(tx: EventSender, watched_apps: Vec<String>) -> Result<(), String> {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }

        let listener = UserNotificationListener::Current()
            .map_err(|e| format!("获取 UserNotificationListener 失败：{e}"))?;

        let access = match listener.GetAccessStatus() {
            Ok(status) if status == UserNotificationListenerAccessStatus::Allowed => status,
            _ => listener
                .RequestAccessAsync()
                .map_err(|e| format!("请求通知访问权限失败：{e}"))?
                .join()
                .map_err(|e| format!("等待通知访问授权失败：{e}"))?,
        };
        if access != UserNotificationListenerAccessStatus::Allowed {
            return Err("用户未允许访问系统通知".to_string());
        }

        // 记录启动时已有的通知 id，只对之后新增的通知弹卡片
        let mut seen: HashSet<u32> = HashSet::new();
        if let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) {
            if let Ok(list) = op.join() {
                for notification in list {
                    if let Ok(id) = notification.Id() {
                        seen.insert(id);
                    }
                }
            }
        }
        let seen = Arc::new(Mutex::new(seen));

        let listener_for_cb = listener.clone();
        let tx_for_cb = Arc::clone(&tx);
        let seen_for_cb = Arc::clone(&seen);
        let watched_for_cb = watched_apps.clone();

        let handler = TypedEventHandler::<
            UserNotificationListener,
            UserNotificationChangedEventArgs,
        >::new(move |_sender, args| {
            let args = args.ok()?;
            if args.ChangeKind()? != UserNotificationChangedKind::Added {
                return Ok(());
            }
            let id = args.UserNotificationId()?;
            {
                let mut guard = seen_for_cb.lock().unwrap_or_else(|e| e.into_inner());
                if !guard.insert(id) {
                    return Ok(());
                }
            }
            let Ok(notification) = listener_for_cb.GetNotification(id) else {
                return Ok(());
            };
            if let Some(event) = build_event(&notification, &watched_for_cb) {
                let guard = tx_for_cb.lock().unwrap_or_else(|e| e.into_inner());
                let _ = guard.send(event);
            }
            Ok(())
        });

        // 注册回调后线程常驻等待事件；handler / listener / token 保持存活直到进程结束
        let _token = listener
            .NotificationChanged(&handler)
            .map_err(|e| format!("注册通知监听失败：{e}"))?;
        let _keep_alive = (handler, listener);
        loop {
            std::thread::park();
        }
    }

    fn build_event(notification: &UserNotification, watched_apps: &[String]) -> Option<NotifEvent> {
        let app = notification
            .AppInfo()
            .ok()?
            .DisplayInfo()
            .ok()?
            .DisplayName()
            .ok()?
            .to_string_lossy();
        let app = app.trim().to_string();
        if !app_matches(&app, watched_apps) {
            return None;
        }

        let texts = extract_texts(notification);
        let (title, raw_body) = match texts.split_first() {
            Some((first, rest)) => (first.clone(), rest.join(" · ")),
            None => return None,
        };
        let title = title.trim().to_string();
        if title.is_empty() && raw_body.trim().is_empty() {
            return None;
        }
        let body = normalize_body(&raw_body);
        Some(NotifEvent {
            app: if app.is_empty() {
                "系统通知".to_string()
            } else {
                app
            },
            title: if title.is_empty() {
                "新通知".to_string()
            } else {
                title
            },
            body,
        })
    }

    fn extract_texts(notification: &UserNotification) -> Vec<String> {
        let Ok(inner) = notification.Notification() else {
            return Vec::new();
        };
        let Ok(visual) = inner.Visual() else {
            return Vec::new();
        };
        let Ok(template) = KnownNotificationBindings::ToastGeneric() else {
            return Vec::new();
        };
        let Ok(binding) = visual.GetBinding(&template) else {
            return Vec::new();
        };
        let Ok(elements) = binding.GetTextElements() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for element in elements {
            if let Ok(text) = element.Text() {
                let value = text.to_string_lossy();
                if !value.trim().is_empty() {
                    out.push(value);
                }
            }
        }
        out
    }
}
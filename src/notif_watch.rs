//! WinRT 系统通知监听：`UserNotificationListener` 后台线程持续拉取 + 事件回调唤醒，
//! 提取应用显示名 / AUMID / 标题 / 正文后经 channel 交给主线程 `poll_timer`。
//!
//! - 同时用 `AppInfo.DisplayInfo.DisplayName` 与 `AppUserModelId` 做大小写不敏感子串匹配
//!   （并归一化空格/连字符，兼容 `KDE Connect` / `kdeconnect` / `Telegram` / `AyuGram`）；
//! - 每次持续调用 `GetNotificationsAsync(Toast)` 轮询新 ID，不依赖一次性拉取；
//! - 权限未授权 / 失败 / 不支持通过 channel 上报主线程（弹一次提示）并写入日志，绝不静默失败；
//! - 文本提取兼容 ToastGeneric 缺失或个别字段为空，仍保留整条通知。

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct NotifEvent {
    pub app: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifAccessState {
    Unknown,
    Allowed,
    Denied,
    Unsupported,
}

impl NotifAccessState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "检测中",
            Self::Allowed => "已授权",
            Self::Denied => "未授权",
            Self::Unsupported => "不支持",
        }
    }

    pub fn code(self) -> i32 {
        match self {
            Self::Unknown => 0,
            Self::Allowed => 1,
            Self::Denied => 2,
            Self::Unsupported => 3,
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Self::Unknown => "正在检测系统通知监听权限…",
            Self::Allowed => "已授权：正在持续监听系统通知",
            Self::Denied => "未授权：请在系统设置中允许本应用访问通知，或点击「重新申请」",
            Self::Unsupported => "当前系统不支持 UserNotificationListener",
        }
    }
}

#[derive(Debug, Clone)]
pub enum NotifMsg {
    Event(NotifEvent),
    Access(NotifAccessState),
    Error(String),
}

pub struct NotifWatchHandle {
    rx: Receiver<NotifMsg>,
    status: Arc<Mutex<NotifAccessState>>,
    watched: Arc<Mutex<Vec<String>>>,
    request_tx: Sender<()>,
}

impl NotifWatchHandle {
    pub fn start(watched_apps: Vec<String>) -> Self {
        let (tx, rx) = mpsc::channel::<NotifMsg>();
        let (request_tx, request_rx) = mpsc::channel::<()>();
        let status = Arc::new(Mutex::new(NotifAccessState::Unknown));
        let watched = Arc::new(Mutex::new(watched_apps));

        #[cfg(windows)]
        {
            let tx = tx;
            let status = Arc::clone(&status);
            let watched = Arc::clone(&watched);
            let _ = std::thread::Builder::new()
                .name("notif-watch".to_string())
                .spawn(move || {
                    windows_impl::run_listener(tx, request_rx, status, watched);
                });
        }
        #[cfg(not(windows))]
        {
            let _ = (tx, request_rx, &status, &watched);
        }

        Self {
            rx,
            status,
            watched,
            request_tx,
        }
    }

    pub fn status(&self) -> NotifAccessState {
        *self
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn status_text(&self) -> String {
        self.status().detail().to_string()
    }

    pub fn status_code(&self) -> i32 {
        self.status().code()
    }

    /// 设置页保存后热更新 WatchedApps（无需重启）
    pub fn set_watched_apps(&self, apps: Vec<String>) {
        *self.watched.lock().unwrap_or_else(|e| e.into_inner()) = apps;
    }

    /// 设置页点击「重新申请」：唤醒后台线程重新调用 RequestAccessAsync
    pub fn request_access(&self) {
        let _ = self.request_tx.send(());
    }

    pub fn drain(&self) -> Vec<NotifMsg> {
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
    truncate_chars(result.trim(), 1200)
}

fn compact_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// 同时对照 DisplayName 与 AUMID 做大小写不敏感子串匹配；归一化去除空格/符号兼容 kdeconnect。
fn app_matches(app_names: &[String], watched_apps: &[String]) -> bool {
    let wanted: Vec<String> = watched_apps
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if wanted.is_empty() {
        // 设置页把所有来源开关都关闭时 watched_apps 为空：此时不应放行所有通知
        return false;
    }
    let names: Vec<(String, String)> = app_names
        .iter()
        .map(|s| (s.trim().to_lowercase(), compact_key(s)))
        .filter(|(raw, compact)| !raw.is_empty() && !compact.is_empty())
        .collect();
    if names.is_empty() {
        // 应用元数据缺失时不丢弃整条通知
        return true;
    }
    for w in &wanted {
        let w_compact = compact_key(w);
        if w_compact.is_empty() {
            continue;
        }
        for (raw, compact) in &names {
            if raw.contains(w) || compact.contains(&w_compact) {
                return true;
            }
        }
    }
    false
}

fn log_line(message: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("md3-notify-rust-notif.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{}", message);
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    };
    use windows::UI::Notifications::{
        KnownNotificationBindings, NotificationKinds, UserNotification,
        UserNotificationChangedEventArgs, UserNotificationChangedKind,
    };
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    fn set_status(
        tx: &Sender<NotifMsg>,
        status: &Arc<Mutex<NotifAccessState>>,
        next: NotifAccessState,
    ) {
        let changed = {
            let mut guard = status.lock().unwrap_or_else(|e| e.into_inner());
            if *guard == next {
                false
            } else {
                *guard = next;
                true
            }
        };
        if changed {
            log_line(&format!("[notif] access -> {}", next.label()));
            let _ = tx.send(NotifMsg::Access(next));
        }
    }

    pub fn run_listener(
        tx: Sender<NotifMsg>,
        request_rx: Receiver<()>,
        status: Arc<Mutex<NotifAccessState>>,
        watched: Arc<Mutex<Vec<String>>>,
    ) {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let listener = match UserNotificationListener::Current() {
            Ok(l) => l,
            Err(err) => {
                let msg = format!("获取 UserNotificationListener 失败：{err}");
                log_line(&format!("[notif] {msg}"));
                set_status(&tx, &status, NotifAccessState::Unsupported);
                let _ = tx.send(NotifMsg::Error(msg));
                return;
            }
        };

        let mut access = listener
            .GetAccessStatus()
            .unwrap_or(UserNotificationListenerAccessStatus::Unspecified);
        let mut seen: HashSet<u32> = HashSet::new();
        let mut seen_initialized = false;
        let mut last_error_log: Option<Instant> = None;
        let mut last_error_text = String::new();
        let wake = Arc::new(AtomicBool::new(false));
        let mut _handler_keep: Option<
            TypedEventHandler<UserNotificationListener, UserNotificationChangedEventArgs>,
        > = None;
        let mut _token_keep: Option<i64> = None;

        loop {
            let requested = request_rx.try_recv().is_ok();
            if requested {
                if access != UserNotificationListenerAccessStatus::Allowed {
                    access = match listener.RequestAccessAsync() {
                        Ok(op) => match op.join() {
                            Ok(status) => status,
                            Err(err) => {
                                let msg = format!("等待通知访问授权失败：{err}");
                                log_line(&format!("[notif] {msg}"));
                                let _ = tx.send(NotifMsg::Error(msg));
                                UserNotificationListenerAccessStatus::Unspecified
                            }
                        },
                        Err(err) => {
                            let msg = format!("请求通知访问权限失败：{err}");
                            log_line(&format!("[notif] {msg}"));
                            let _ = tx.send(NotifMsg::Error(msg));
                            UserNotificationListenerAccessStatus::Unspecified
                        }
                    }
                } else {
                    access = listener
                        .GetAccessStatus()
                        .unwrap_or(UserNotificationListenerAccessStatus::Unspecified);
                }
            } else if access != UserNotificationListenerAccessStatus::Allowed {
                // 用户可能在系统设置里手动授权：定期复查状态
                if let Ok(latest) = listener.GetAccessStatus() {
                    access = latest;
                }
            }

            if access == UserNotificationListenerAccessStatus::Allowed {
                set_status(&tx, &status, NotifAccessState::Allowed);
                if !seen_initialized {
                    // 启动已有通知 id 记为已见（只监听之后的新通知）
                    match listener.GetNotificationsAsync(NotificationKinds::Toast) {
                        Ok(op) => match op.join() {
                            Ok(list) => {
                                for n in list {
                                    if let Ok(id) = n.Id() {
                                        seen.insert(id);
                                    }
                                }
                            }
                            Err(err) => {
                                log_line(&format!("[notif] 初始 GetNotificationsAsync 失败：{err}"));
                            }
                        },
                        Err(err) => {
                            log_line(&format!("[notif] 初始 GetNotificationsAsync 调用失败：{err}"));
                        }
                    }
                    seen_initialized = true;
                    // 注册事件回调仅用于唤醒，真正拉取统一走下方 GetNotificationsAsync 轮询
                    let wake_cb = Arc::clone(&wake);
                    let handler = TypedEventHandler::<
                        UserNotificationListener,
                        UserNotificationChangedEventArgs,
                    >::new(move |_sender, args| {
                        if let Ok(args) = args.ok() {
                            if let Ok(kind) = args.ChangeKind() {
                                if kind == UserNotificationChangedKind::Added {
                                    wake_cb.store(true, Ordering::SeqCst);
                                }
                            }
                        }
                        Ok(())
                    });
                    match listener.NotificationChanged(&handler) {
                        Ok(token) => {
                            _handler_keep = Some(handler);
                            _token_keep = Some(token);
                        }
                        Err(err) => log_line(&format!("[notif] 注册通知监听失败：{err}")),
                    }
                }

                // 每轮持续拉取通知列表（事件回调 + 轮询双保险，绝不漏处理）
                let watched_now = watched
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                match listener.GetNotificationsAsync(NotificationKinds::Toast) {
                    Ok(op) => match op.join() {
                        Ok(list) => {
                            wake.store(false, Ordering::SeqCst);
                            for notification in list {
                                let Ok(id) = notification.Id() else { continue };
                                if !seen.insert(id) {
                                    continue;
                                }
                                if let Some(event) = build_event(&notification, &watched_now) {
                                    log_line(&format!(
                                        "[notif] event id={id} app={} title={}",
                                        event.app, event.title
                                    ));
                                    let _ = tx.send(NotifMsg::Event(event));
                                }
                            }
                        }
                        Err(err) => {
                            let text = format!("GetNotificationsAsync 等待失败：{err}");
                            if last_error_text != text
                                || last_error_log
                                    .map(|t| t.elapsed() > Duration::from_secs(30))
                                    .unwrap_or(true)
                            {
                                log_line(&format!("[notif] {text}"));
                                last_error_text = text.clone();
                                last_error_log = Some(Instant::now());
                                let _ = tx.send(NotifMsg::Error(text));
                            }
                        }
                    },
                    Err(err) => {
                        let text = format!("GetNotificationsAsync 调用失败：{err}");
                        if last_error_text != text
                            || last_error_log
                                .map(|t| t.elapsed() > Duration::from_secs(30))
                                .unwrap_or(true)
                        {
                            log_line(&format!("[notif] {text}"));
                            last_error_text = text.clone();
                            last_error_log = Some(Instant::now());
                            let _ = tx.send(NotifMsg::Error(text));
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(450));
            } else {
                let state = if access == UserNotificationListenerAccessStatus::Denied
                    || access == UserNotificationListenerAccessStatus::Unspecified
                {
                    NotifAccessState::Denied
                } else {
                    NotifAccessState::Denied
                };
                set_status(&tx, &status, state);
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }

    fn binding_texts(binding: &windows::UI::Notifications::NotificationBinding, out: &mut Vec<String>) {
        if let Ok(elements) = binding.GetTextElements() {
            for element in elements {
                if let Ok(text) = element.Text() {
                    let value = text.to_string_lossy();
                    let trimmed = value.trim();
                    if !trimmed.is_empty() && !out.iter().any(|t| t.as_str() == trimmed) {
                        out.push(trimmed.to_string());
                    }
                }
            }
        }
    }

    fn extract_texts(notification: &UserNotification) -> Vec<String> {
        let Ok(inner) = notification.Notification() else {
            return Vec::new();
        };
        let Ok(visual) = inner.Visual() else {
            return Vec::new();
        };
        let mut out: Vec<String> = Vec::new();
        if let Ok(template) = KnownNotificationBindings::ToastGeneric() {
            if let Ok(binding) = visual.GetBinding(&template) {
                binding_texts(&binding, &mut out);
            }
        }
        if out.is_empty() {
            if let Ok(bindings) = visual.Bindings() {
                for binding in bindings {
                    binding_texts(&binding, &mut out);
                }
            }
        }
        out
    }

    fn build_event(notification: &UserNotification, watched_apps: &[String]) -> Option<NotifEvent> {
        // 任意一项元数据缺失都不丢弃整条通知
        let app_info = notification.AppInfo().ok();
        let mut display_name = String::new();
        let mut aumid = String::new();
        if let Some(info) = app_info.as_ref() {
            if let Ok(display_info) = info.DisplayInfo() {
                if let Ok(name) = display_info.DisplayName() {
                    display_name = name.to_string_lossy().trim().to_string();
                }
            }
            if let Ok(id) = info.AppUserModelId() {
                aumid = id.to_string_lossy().trim().to_string();
            }
        }
        if !app_matches(
            &[display_name.clone(), aumid.clone()],
            watched_apps,
        ) {
            return None;
        }

        let texts = extract_texts(notification);
        let mut iter = texts.into_iter().filter(|t| !t.trim().is_empty());
        let title = iter.next().unwrap_or_default();
        let raw_body = iter.collect::<Vec<_>>().join(" · ");
        let title = title.trim().to_string();
        let body = normalize_body(&raw_body);
        let app = if !display_name.is_empty() {
            display_name
        } else if !aumid.is_empty() {
            aumid
        } else {
            "系统通知".to_string()
        };
        Some(NotifEvent {
            app,
            title: if title.is_empty() { "新通知".to_string() } else { title },
            body,
        })
    }
}

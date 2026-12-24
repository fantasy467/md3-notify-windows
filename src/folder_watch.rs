use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const DEDUPE_WINDOW: Duration = Duration::from_secs(4);

pub fn is_ignored_temp_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let lower = name.to_ascii_lowercase();
    lower.starts_with("~$")
        || lower.starts_with(".syncthing.")
        || lower.ends_with(".tmp")
        || lower.ends_with(".crdownload")
        || lower.ends_with(".part")
        || lower.ends_with(".opdownload")
}

pub struct FolderWatchHandle {
    _watcher: RecommendedWatcher,
    rx: Receiver<PathBuf>,
    recent: HashMap<PathBuf, Instant>,
}

impl FolderWatchHandle {
    pub fn start(folders: &[String], include_subdirs: bool) -> notify::Result<Option<Self>> {
        let valid: Vec<PathBuf> = folders
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .collect();
        if valid.is_empty() {
            return Ok(None);
        }

        let (tx, rx) = mpsc::channel::<PathBuf>();
        let mut watcher = RecommendedWatcher::new(
            move |res: notify::Result<Event>| {
                if let Ok(event) = res {
                    if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                        for path in event.paths {
                            if path.is_file() && !is_ignored_temp_file(&path) {
                                let _ = tx.send(path);
                            }
                        }
                    }
                }
            },
            Config::default(),
        )?;

        let mode = if include_subdirs {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };

        for dir in valid {
            let _ = watcher.watch(&dir, mode);
        }

        Ok(Some(Self {
            _watcher: watcher,
            rx,
            recent: HashMap::new(),
        }))
    }

    /// 非阻塞弹出已去重的新文件事件（4 秒窗口防抖）
    pub fn drain_debounced(&mut self) -> Vec<PathBuf> {
        let now = Instant::now();
        self.recent.retain(|_, t| now.duration_since(*t) < DEDUPE_WINDOW);

        let mut out = Vec::new();
        while let Ok(path) = self.rx.try_recv() {
            if self.recent.contains_key(&path) {
                continue;
            }
            self.recent.insert(path.clone(), now);
            out.push(path);
        }
        out
    }
}

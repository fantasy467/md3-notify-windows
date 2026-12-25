use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const DEDUPE_WINDOW: Duration = Duration::from_secs(4);
/// 文件创建/改名事件后延迟 250ms 再确认文件仍存在，避免临时文件改名产生重复通知
const CONFIRM_DELAY: Duration = Duration::from_millis(250);

const MEDIA_DOC_EXTENSIONS: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".tif", ".tiff", ".heic", ".avif", ".svg",
    ".mp4", ".mkv", ".mov", ".avi", ".wmv", ".flv", ".webm", ".m4v", ".mpg", ".mpeg", ".ts",
    ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".txt", ".md", ".zip", ".rar",
    ".7z",
];

/// 判断是否为“常见媒体/文档后缀 + `.` + 4–10 位字母数字随机后缀”的临时文件，
/// 例如 PixPin 的 `截图.png.RSqJxM`。
fn is_media_with_random_suffix(lower_name: &str) -> bool {
    let Some((base, suffix)) = lower_name.rsplit_once('.') else {
        return false;
    };
    if suffix.len() < 4 || suffix.len() > 10 || !suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return false;
    }
    MEDIA_DOC_EXTENSIONS.iter().any(|ext| base.ends_with(ext))
}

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
        || is_media_with_random_suffix(&lower)
}

pub struct FolderWatchHandle {
    _watcher: RecommendedWatcher,
    rx: Receiver<PathBuf>,
    recent: HashMap<PathBuf, Instant>,
    /// 等确认延迟的候选路径 → 到期时间
    pending: HashMap<PathBuf, Instant>,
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
            pending: HashMap::new(),
        }))
    }

    /// 非阻塞弹出已去重的新文件事件（4 秒窗口防抖 + 250ms 存活确认）
    pub fn drain_debounced(&mut self) -> Vec<PathBuf> {
        let now = Instant::now();
        self.recent.retain(|_, t| now.duration_since(*t) < DEDUPE_WINDOW);

        while let Ok(path) = self.rx.try_recv() {
            if self.recent.contains_key(&path) || is_ignored_temp_file(&path) {
                continue;
            }
            // 首次进入等待队列时设定 250ms 到期；后续多余的 Modify 事件不无限延后
            self.pending
                .entry(path)
                .or_insert_with(|| now + CONFIRM_DELAY);
        }

        let due: Vec<PathBuf> = self
            .pending
            .iter()
            .filter_map(|(path, deadline)| (*deadline <= now).then(|| path.clone()))
            .collect();
        let mut out = Vec::new();
        for path in due {
            self.pending.remove(&path);
            // 延迟后再次确认文件仍存在，已改名/删除的临时文件不弹窗
            if !path.is_file() || is_ignored_temp_file(&path) || self.recent.contains_key(&path) {
                continue;
            }
            self.recent.insert(path.clone(), now);
            out.push(path);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_pixpin_random_suffix_temp_files() {
        assert!(is_ignored_temp_file(Path::new("截图.png.RSqJxM")));
        assert!(is_ignored_temp_file(Path::new("clip.mp4.XBTSdU")));
        assert!(is_ignored_temp_file(Path::new("doc.pdf.a1b2c3d4")));
        assert!(!is_ignored_temp_file(Path::new("截图.png")));
        assert!(!is_ignored_temp_file(Path::new("notes.txt")));
        assert!(!is_ignored_temp_file(Path::new("image.png.abc")));
    }
}

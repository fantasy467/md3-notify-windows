use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// 与现有 PowerShell 版 `notify_history.json` 完全同构：
/// 沿用 PascalCase 字段 `Time / Kind / Source / Title / Body / Full`，
/// 额外保留可选的 `TargetPath`（旧版 PowerShell 读取时会忽略未知字段）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HistoryItem {
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub full: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
}

/// 轻量按需历史记录存储（不预热窗口，默认仅保留 50 条）
pub struct HistoryStore {
    file: PathBuf,
    max_items: usize,
    items: Vec<HistoryItem>,
}

impl HistoryStore {
    pub fn new(base_dir: &Path, max_items: usize) -> Self {
        let max_items = max_items.max(1);
        let file = base_dir.join("notify_history.json");
        let items = Self::read_from_disk(&file, max_items);
        Self {
            file,
            max_items,
            items,
        }
    }

    fn read_from_disk(path: &Path, max_items: usize) -> Vec<HistoryItem> {
        let Ok(raw) = fs::read_to_string(path) else {
            return Vec::new();
        };
        let cleaned = raw.trim_start_matches('\u{feff}');
        // 兼容数组（标准）与单对象（PowerShell ConvertTo-Json 单条时的历史遗留格式）
        let mut parsed: Vec<HistoryItem> = match serde_json::from_str::<Vec<HistoryItem>>(cleaned) {
            Ok(items) => items,
            Err(_) => serde_json::from_str::<HistoryItem>(cleaned)
                .map(|item| vec![item])
                .unwrap_or_default(),
        };
        parsed.retain(|item| !item.title.is_empty() || !item.body.is_empty());
        parsed.truncate(max_items);
        parsed
    }

    /// 写入一条历史记录（完整正文与展示正文相同、无来源）
    #[allow(dead_code)]
    pub fn push(&mut self, kind: &str, title: &str, body: &str, target_path: Option<String>) {
        self.push_with(kind, "", title, body, body, target_path);
    }

    /// 写入一条历史记录：`full` 用于点击复制时的完整正文，`source` 为来源应用 / 类别
    #[allow(clippy::too_many_arguments)]
    pub fn push_with(
        &mut self,
        kind: &str,
        source: &str,
        title: &str,
        body: &str,
        full: &str,
        target_path: Option<String>,
    ) {
        let entry = HistoryItem {
            time: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            kind: kind.to_string(),
            source: source.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            full: if full.is_empty() { body.to_string() } else { full.to_string() },
            target_path,
        };
        self.items.insert(0, entry);
        self.items.truncate(self.max_items);
        self.flush();
    }

    pub fn items(&self) -> &[HistoryItem] {
        &self.items
    }

    /// 清空全部历史记录并立即落盘（托盘「清空通知历史」）
    pub fn clear(&mut self) {
        self.items.clear();
        self.flush();
    }

    /// 设置窗口应用新上限后立即裁剪并落盘
    pub fn set_max_items(&mut self, max_items: usize) {
        let max_items = max_items.max(1);
        if self.max_items == max_items {
            return;
        }
        self.max_items = max_items;
        if self.items.len() > max_items {
            self.items.truncate(max_items);
            self.flush();
        }
    }

    /// 先写临时文件再替换，避免写入中途崩溃留下半截 JSON
    pub fn flush(&self) {
        let Ok(json) = serde_json::to_string_pretty(&self.items) else {
            return;
        };
        let tmp = self.file.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &self.file);
        }
    }
}
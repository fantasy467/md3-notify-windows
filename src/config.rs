use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_HISTORY_MAX_ITEMS: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct AppConfig {
    pub card_position: String,
    pub top_offset_px: i32,
    pub edge_offset_px: i32,
    pub clip_display_ms: u64,
    pub notif_display_ms: u64,
    pub send_success_ms: u64,
    pub corner_radius: i32,
    pub max_stacked_toasts: usize,
    pub toast_gap_px: i32,
    /// 原有 PowerShell 脚本中的阴影留白（默认 18px），保留以兼容包含该键的旧配置
    pub shadow_margin_px: i32,
    pub notif_sound_enabled: bool,
    pub clip_sound_enabled: bool,
    pub notif_sound_file: String,
    /// 托盘「通知开关 ▸」实时开关（无需重启，写入配置持久化）
    pub pause_clipboard_notifications: bool,
    pub pause_other_notifications: bool,
    pub mute_notification_sounds: bool,
    pub device_id: String,
    pub device_label: String,
    pub watched_apps: Vec<String>,
    pub telegram_exe_path: String,
    pub sync_trayzor_folder: String,
    pub watch_folders_enabled: bool,
    pub watch_folders: Vec<String>,
    pub watch_folders_include_subdirs: bool,
    pub phone_scrcpy_enabled: bool,
    pub auto_open_scrcpy: bool,
    pub scrcpy_exe_path: String,
    pub scrcpy_serial: String,
    pub scrcpy_args: String,
    pub toggle_hotkey: String,
    /// 历史记录默认上限：50 条（不再预热窗口，打开更快、常驻更省内存）
    pub history_max_items: usize,
    /// 通知历史窗口上次关闭时的位置与大小（物理像素，下次打开自动恢复并钳制在工作区内）
    pub history_window_x: Option<i32>,
    pub history_window_y: Option<i32>,
    pub history_window_w: Option<i32>,
    pub history_window_h: Option<i32>,
    /// 本地现有 `syncthing.exe` 路径；留空时按程序目录 → PATH → 常见安装位置自动查找
    pub syncthing_exe_path: String,
    /// Syncthing 本地 Web 控制台地址（托盘「打开 Syncthing 控制台」使用）
    pub syncthing_web_url: String,
    /// 启动时是否自动静默拉起本地 `syncthing.exe`（默认关闭，按需手动开启）
    pub auto_start_syncthing: bool,
    /// 保留原有 `_说明_*` 注释键及未来扩展字段，保存时不丢失
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            card_position: "BottomRight".to_string(),
            top_offset_px: 16,
            edge_offset_px: 16,
            clip_display_ms: 1500,
            notif_display_ms: 3000,
            send_success_ms: 2600,
            corner_radius: 12,
            max_stacked_toasts: 5,
            toast_gap_px: 8,
            shadow_margin_px: 12,
            notif_sound_enabled: true,
            clip_sound_enabled: false,
            notif_sound_file: "pixel_warm_soft.wav".to_string(),
            pause_clipboard_notifications: false,
            pause_other_notifications: false,
            mute_notification_sounds: false,
            device_id: String::new(),
            device_label: "My Phone".to_string(),
            watched_apps: vec![
                "KDE Connect".to_string(),
                "AyuGram".to_string(),
                "Telegram".to_string(),
                "SyncTrayzor".to_string(),
            ],
            telegram_exe_path: String::new(),
            sync_trayzor_folder: r"E:\截图".to_string(),
            watch_folders_enabled: true,
            watch_folders: Vec::new(),
            watch_folders_include_subdirs: false,
            phone_scrcpy_enabled: true,
            auto_open_scrcpy: true,
            scrcpy_exe_path: String::new(),
            scrcpy_serial: String::new(),
            scrcpy_args: "--turn-screen-off --stay-awake --no-audio --no-clipboard-autosync --window-height=1080".to_string(),
            toggle_hotkey: "Alt+.".to_string(),
            history_max_items: DEFAULT_HISTORY_MAX_ITEMS,
            history_window_x: None,
            history_window_y: None,
            history_window_w: None,
            history_window_h: None,
            syncthing_exe_path: String::new(),
            syncthing_web_url: "http://127.0.0.1:8384".to_string(),
            auto_start_syncthing: false,
            extra: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    pub fn config_path(base_dir: &Path) -> PathBuf {
        base_dir.join("md3_config.json")
    }

    pub fn load_or_default(base_dir: &Path) -> Self {
        let path = Self::config_path(base_dir);
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let cleaned = raw.trim_start_matches('\u{feff}');
        let mut cfg: Self = serde_json::from_str(cleaned).unwrap_or_default();
        if cfg.history_max_items == 0 {
            cfg.history_max_items = DEFAULT_HISTORY_MAX_ITEMS;
        }
        if cfg.syncthing_web_url.trim().is_empty() {
            cfg.syncthing_web_url = "http://127.0.0.1:8384".to_string();
        }
        cfg
    }

    pub fn save(&self, base_dir: &Path) -> std::io::Result<()> {
        let path = Self::config_path(base_dir);
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }
}

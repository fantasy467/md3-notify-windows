use crate::kde::RunCommandEntry;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_HISTORY_MAX_ITEMS: usize = 50;

/// 默认允许手机触发的远程命令（可在设置页 KDE Connect 中增删改）。
pub fn default_run_command_entries() -> Vec<RunCommandEntry> {
    let entry = |key: &str, name: &str, command: &str| RunCommandEntry {
        key: key.to_string(),
        name: name.to_string(),
        command: command.to_string(),
    };
    vec![
        entry("lock_screen", "锁屏", "rundll32.exe user32.dll,LockWorkStation"),
        entry("shutdown_now", "立即关机", "shutdown /s /t 0"),
        entry("restart_now", "重启电脑", "shutdown /r /t 0"),
        entry("shutdown_10m", "10分钟后关机", "shutdown /s /t 600"),
        entry("shutdown_30m", "30分钟后关机", "shutdown /s /t 1800"),
        entry("shutdown_60m", "60分钟后关机", "shutdown /s /t 3600"),
        entry("shutdown_cancel", "取消定时关机", "shutdown /a"),
        entry("logoff", "注销当前用户", "shutdown /l"),
        entry("sleep", "睡眠", "rundll32.exe powrprof.dll,SetSuspendState 0,1,0"),
        entry("open_notepad", "打开记事本", "notepad.exe"),
        entry("open_calc", "打开计算器", "calc.exe"),
        entry("open_explorer", "打开资源管理器", "explorer.exe"),
        entry("open_paint", "打开画图", "start \"\" mspaint.exe"),
        entry("open_taskmgr", "打开任务管理器", "start \"\" taskmgr.exe"),
        entry("open_control", "打开控制面板", "start \"\" control.exe"),
        entry("open_settings", "打开 Windows 设置", "start \"\" ms-settings:"),
        entry("open_downloads", "打开下载文件夹", "explorer.exe shell:Downloads"),
        entry("open_desktop", "打开桌面文件夹", "explorer.exe shell:Desktop"),
        entry("open_snipping", "截图（框选）", "start \"\" ms-screenclip:"),
        entry("open_powershell", "打开 PowerShell", "start \"\" powershell.exe"),
        entry("open_cmd", "打开命令提示符", "start \"\" cmd.exe"),
    ]
}

/// 远程命令预设版本：0 = v2.14.0 旧配置（只有 4 条默认命令），1 = 扩充后的完整预设列表。
const RUNCOMMAND_PRESETS_VERSION: u32 = 1;
/// v2.14.0 旧预设的 key：迁移时只给旧配置追加新增预设，不复活用户主动删掉的旧命令。
const LEGACY_RUNCOMMAND_KEYS: &[&str] = &["lock_screen", "open_notepad", "open_calc", "open_explorer"];

/// 配置里的命令列表 → 设置页多行文本（每行 `名称=命令`）。
pub fn run_commands_to_text(entries: &[RunCommandEntry]) -> String {
    entries
        .iter()
        .filter(|e| !e.name.trim().is_empty() && !e.command.trim().is_empty())
        .map(|e| format!("{}={}", e.name.trim(), e.command.trim()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn slugify_run_command_key(name: &str, index: usize) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    let slug = slug.trim_matches('_');
    if slug.is_empty() {
        format!("cmd_{}", index + 1)
    } else {
        format!("cmd_{}", slug.chars().take(24).collect::<String>())
    }
}

/// 解析设置页命令文本（每行 `名称=命令`，支持全角 `＝`；`#` 开头为注释）。
/// 同名/同内容旧条目沿用原 key，删改后保持手机端已收藏/桌面快捷方式尽量稳定。
/// 无效行直接忽略；仅列表中的命令会被接受执行。
pub fn parse_run_commands_text(text: &str, previous: &[RunCommandEntry]) -> Vec<RunCommandEntry> {
    let mut result: Vec<RunCommandEntry> = Vec::new();
    let mut used_keys: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((idx, sep_len)) = line.char_indices().find_map(|(i, ch)| match ch {
            '=' => Some((i, 1usize)),
            '＝' => Some((i, ch.len_utf8())),
            _ => None,
        }) else {
            continue;
        };
        let name = line[..idx].trim();
        let command = line[idx + sep_len..].trim();
        if name.is_empty() || command.is_empty() {
            continue;
        }
        let existing = previous
            .iter()
            .find(|e| e.name.trim() == name && e.command.trim() == command)
            .or_else(|| previous.iter().find(|e| e.name.trim() == name));
        let base_key = existing
            .map(|e| e.key.trim().to_string())
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| slugify_run_command_key(name, result.len()));
        let mut key = base_key.clone();
        let mut n = 2usize;
        while used_keys.iter().any(|k| k == &key) {
            key = format!("{base_key}_{n}");
            n += 1;
        }
        used_keys.push(key.clone());
        result.push(RunCommandEntry {
            key,
            name: name.to_string(),
            command: command.to_string(),
        });
    }
    result
}

/// 单个投屏设备的窗口位置（物理像素）
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct ScrcpyWindowPosition {
    pub x: i32,
    pub y: i32,
}

/// 单个应用的通知规则（用于 WatchedApps 内的具体软件；缺省时回退到全局 NotifDisplayMs / NotifSoundEnabled）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct SourceNotifyRule {
    pub display_ms: u64,
    pub sound_enabled: bool,
    /// 音效预设：default / system_notify / system_message / system_email / chime / warning / error / mute
    pub sound_preset: String,
}

impl Default for SourceNotifyRule {
    fn default() -> Self {
        Self {
            display_ms: 3000,
            sound_enabled: true,
            sound_preset: "default".to_string(),
        }
    }
}

impl SourceNotifyRule {
    /// 有效音效 ID：静音关闭时忽略预设；旧配置只有 SoundEnabled 时启用即 default
    pub fn sound_preset_id(&self) -> &str {
        if !self.sound_enabled {
            return "mute";
        }
        let preset = self.sound_preset.trim();
        if preset.is_empty() || preset == "mute" {
            "default"
        } else {
            preset
        }
    }
}

/// 归一化音效预设，保证旧布尔开关与新预设字段一致
pub fn normalize_sound_preset(preset: Option<&str>, enabled: bool) -> String {
    if !enabled {
        return "mute".to_string();
    }
    let p = preset.unwrap_or("default").trim();
    if p.is_empty() || p == "mute" {
        "default".to_string()
    } else {
        p.to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct AppConfig {
    pub card_position: String,
    pub top_offset_px: i32,
    pub edge_offset_px: i32,
    pub clip_display_ms: u64,
    pub notif_display_ms: u64,
    /// 文件夹监控通知停留时长（None = 继承 NotifDisplayMs，兼容旧配置）
    pub folder_display_ms: Option<u64>,
    /// 文件夹监控提示音开关（None = 继承 NotifSoundEnabled，兼容旧配置）
    pub folder_sound_enabled: Option<bool>,
    /// 分软件通知规则：键为 kdeconnect / telegram / ayugram / synctrayzor（缺失时继承其它通知默认规则）
    pub source_notify_rules: BTreeMap<String, SourceNotifyRule>,
    pub send_success_ms: u64,
    /// 发送失败卡片停留时长（ms）
    pub send_failure_ms: u64,
    /// 发送前立即显示 MD3E 变形加载进度卡片
    pub send_show_progress_card: bool,
    /// 发送中卡片固定底部置底
    pub send_pin_progress_bottom: bool,
    /// 发送完成播放提示音（受全局静音约束；保留兼容旧配置）
    pub send_sound_enabled: bool,
    /// 文件传送通知开关（发送进度/成功/失败卡片）
    pub send_notify_enabled: bool,
    /// 文件传送完成提示音预设（None = default；兼容旧 SendSoundEnabled）
    pub send_sound_preset: Option<String>,
    pub corner_radius: i32,
    pub max_stacked_toasts: usize,
    pub toast_gap_px: i32,
    /// 原有 PowerShell 脚本中的阴影留白（默认 18px），保留以兼容包含该键的旧配置
    pub shadow_margin_px: i32,
    pub notif_sound_enabled: bool,
    pub clip_sound_enabled: bool,
    /// 其它通知 / 剪贴板通知 / 文件夹通知的音效预设（None = default；兼容旧 NotifSoundEnabled/ClipSoundEnabled）
    pub notif_sound_preset: Option<String>,
    pub clip_sound_preset: Option<String>,
    pub folder_sound_preset: Option<String>,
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
    /// 是否允许同时投屏多台设备（按 serial 维护多实例表；默认 true）
    pub allow_multi_scrcpy: bool,
    /// 开机自启偏好（默认开启；启动时据此同步 HKCU Run 项，托盘与设置页共用同一状态）
    #[serde(rename = "AutoStart")]
    pub autostart: bool,
    /// 跟随系统界面字体（兼容 noMeiryoUI）；默认关闭，开启后重启应用生效
    pub follow_system_font: bool,
    /// 深浅模式：system（跟随系统）/ light / dark
    pub theme_mode: String,
    /// 主题色预设 ID（13套内置，默认 cloud_blue 云海蓝）
    pub theme_preset: String,
    /// 按设备序列号（小写）记住上次投屏窗口位置，下次启动自动传 --window-x/--window-y
    pub scrcpy_window_positions: BTreeMap<String, ScrcpyWindowPosition>,
    pub scrcpy_exe_path: String,
    /// adb.exe 路径；留空时自动跟随 scrcpy.exe 所在目录
    pub adb_path: String,
    pub scrcpy_serial: String,
    pub scrcpy_args: String,
    pub toggle_hotkey: String,
    /// 同类状态卡片原地替换（默认 true，例如 scrcpy_state / kde_send_<hash>）
    pub replace_same_key_toast: bool,
    /// 常驻卡片（发送中等 sticky）固定底部置底分区（默认 true）
    pub pin_sticky_toast_bottom: bool,
    /// 禁用动画（减少动效）
    pub disable_animations: bool,
    /// 通知卡片宽度（逻辑像素，默认 360）
    pub card_width_px: i32,
    /// 通知卡片正文字号（px，10–24，默认 12；标题按比例同步放大）
    pub notif_font_size_px: i32,
    /// 点击文件/截图通知卡片的默认行为：reveal / open
    pub folder_click_action: String,
    /// 点击剪贴板通知卡片的默认行为：editor / copy
    pub clip_click_action: String,
    /// 历史记录默认上限：50 条（不再预热窗口，打开更快、常驻更省内存）
    pub history_max_items: usize,
    /// 通知历史窗口上次关闭时的位置与大小（物理像素，下次打开自动恢复并钳制在工作区内）
    pub history_window_x: Option<i32>,
    pub history_window_y: Option<i32>,
    pub history_window_w: Option<i32>,
    pub history_window_h: Option<i32>,
    /// 本地现有 `syncthing.exe` 路径；留空时按程序目录 → PATH → 常见安装位置自动查找
    pub syncthing_exe_path: String,
    /// Syncthing 本地 Web 控制台 / REST 地址（默认 http://127.0.0.1:8384；留空/默认时自动读取 config.xml 监听地址）
    pub syncthing_web_url: String,
    /// Syncthing 数据 / 配置目录（可选 `--home`；留空自动识别 %LOCALAPPDATA%\Syncthing 等）
    pub syncthing_home_dir: String,
    /// Syncthing REST API Key 手动覆盖（高级选项；留空自动读取 config.xml `<apikey>`，不写入日志）
    pub syncthing_api_key: String,
    /// 启动时是否自动静默拉起本地 `syncthing.exe`（默认关闭，按需手动开启）
    pub auto_start_syncthing: bool,
    /// kdeconnect-cli 路径；留空自动检测 PATH / Store WindowsApps / 常见安装目录
    pub kdeconnect_cli_path: String,
    /// 启用内置 Rust KDE Connect 服务（直接与手机端 KDE Connect 通信，不再依赖官方桌面版）
    pub kde_builtin_enabled: bool,
    /// 自动接受手机发起的配对请求（默认关闭；由手机端接受电脑发起的配对更安全）
    pub kde_builtin_auto_accept: bool,
    /// 内置 KDE 设备名（显示在手机 KDE Connect 的设备列表中）
    pub kde_builtin_device_name: String,
    /// 内置 KDE 接收手机文件的保存目录（留空使用数据目录下 received）
    pub kde_builtin_receive_dir: String,
    /// 电脑剪贴板改动自动同步到手机（双向剪贴板的电脑→手机方向）
    pub kde_builtin_clipboard_sync: bool,
    /// 内置 KDE 发送文件时优先使用的已配对设备 ID（留空自动选第一台已连接设备）
    pub kde_builtin_target_id: String,
    /// 是否向手机开放 RunCommand 远程命令插件（默认关闭）
    pub kde_runcommand_enabled: bool,
    /// 允许手机触发的预定义命令列表（key/name/command）
    pub kde_runcommand_commands: Vec<RunCommandEntry>,
    /// 远程命令预设列表版本（用于升级时给旧配置补齐新增默认命令）
    pub kde_runcommand_presets_version: u32,
    /// 设置页新手教程折叠状态：投屏 / KDE Connect / Syncthing（false = 展开）
    pub guide_scrcpy_collapsed: bool,
    pub guide_kde_collapsed: bool,
    pub guide_syncthing_collapsed: bool,
    /// 设置窗口上次关闭时的大小（物理像素），下次打开恢复并居中
    pub settings_window_w: Option<i32>,
    pub settings_window_h: Option<i32>,
    /// 剪贴板编辑窗口上次关闭时的大小（物理像素），下次打开恢复
    pub editor_window_w: Option<i32>,
    pub editor_window_h: Option<i32>,
    /// 保留原有 `_说明_*` 注释键及未来扩展字段，保存时不丢失
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl AppConfig {
    /// 其它应用通知（默认）规则，兼容旧字段 NotifDisplayMs / NotifSoundEnabled
    pub fn default_source_notify_rule(&self) -> SourceNotifyRule {
        SourceNotifyRule {
            display_ms: self.notif_display_ms,
            sound_enabled: self.notif_sound_enabled,
            sound_preset: normalize_sound_preset(
                self.notif_sound_preset.as_deref(),
                self.notif_sound_enabled,
            ),
        }
    }

    /// 剪贴板通知有效音效预设
    pub fn clip_sound_preset_id(&self) -> String {
        normalize_sound_preset(self.clip_sound_preset.as_deref(), self.clip_sound_enabled)
    }

    /// 文件传送完成音效预设（旧配置只有 SendSoundEnabled 时沿用 default / mute）
    pub fn send_sound_preset_id(&self) -> String {
        normalize_sound_preset(self.send_sound_preset.as_deref(), self.send_sound_enabled)
    }

    /// 归一化应用名并返回已知来源键：kdeconnect / telegram / ayugram / synctrayzor
    pub fn source_rule_key(app_name: &str) -> Option<&'static str> {
        let key: String = app_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect();
        if key.contains("kdeconnect") {
            Some("kdeconnect")
        } else if key.contains("telegram") {
            Some("telegram")
        } else if key.contains("ayu") {
            Some("ayugram")
        } else if key.contains("synctrayzor") || key.contains("syncthing") {
            Some("synctrayzor")
        } else {
            None
        }
    }

    /// 文件夹监控规则；旧配置未单独设置时继承其它通知默认规则（包括音效预设）
    pub fn folder_source_notify_rule(&self) -> SourceNotifyRule {
        let enabled = self.folder_sound_enabled.unwrap_or(self.notif_sound_enabled);
        let preset = match self.folder_sound_preset.as_deref() {
            Some(p) => normalize_sound_preset(Some(p), enabled),
            None if self.folder_sound_enabled.is_none() => normalize_sound_preset(
                self.notif_sound_preset.as_deref(),
                enabled,
            ),
            None => normalize_sound_preset(Some("default"), enabled),
        };
        SourceNotifyRule {
            display_ms: self.folder_display_ms.unwrap_or(self.notif_display_ms),
            sound_enabled: enabled,
            sound_preset: preset,
        }
    }

    /// 归一化应用名后解析分软件规则：kdeconnect / telegram / ayugram / synctrayzor，
    /// 其余应用回退到其它通知默认规则。未知键也支持直接从 Map 精确匹配。
    pub fn resolve_app_source_notify_rule(&self, app_name: &str) -> SourceNotifyRule {
        if let Some(rule_key) = Self::source_rule_key(app_name) {
            if let Some(rule) = self.source_notify_rules.get(rule_key) {
                return rule.clone();
            }
        }
        self.default_source_notify_rule()
    }

    /// 按配置键读取具体软件规则（设置页加载用，缺失时回退其它通知默认规则）
    pub fn app_source_notify_rule_by_key(&self, rule_key: &str) -> SourceNotifyRule {
        self.source_notify_rules
            .get(rule_key)
            .map(|r| SourceNotifyRule {
                display_ms: r.display_ms,
                sound_enabled: r.sound_enabled,
                sound_preset: r.sound_preset_id().to_string(),
            })
            .unwrap_or_else(|| self.default_source_notify_rule())
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            card_position: "BottomRight".to_string(),
            top_offset_px: 16,
            edge_offset_px: 16,
            clip_display_ms: 1500,
            notif_display_ms: 3000,
            folder_display_ms: None,
            folder_sound_enabled: None,
            source_notify_rules: BTreeMap::new(),
            send_success_ms: 2600,
            send_failure_ms: 6000,
            send_show_progress_card: true,
            send_pin_progress_bottom: true,
            send_sound_enabled: true,
            send_notify_enabled: true,
            send_sound_preset: None,
            corner_radius: 12,
            max_stacked_toasts: 5,
            toast_gap_px: 8,
            shadow_margin_px: 12,
            notif_sound_enabled: true,
            clip_sound_enabled: false,
            notif_sound_preset: None,
            clip_sound_preset: None,
            folder_sound_preset: None,
            notif_sound_file: "pixel_warm_soft.wav".to_string(),
            pause_clipboard_notifications: false,
            pause_other_notifications: false,
            mute_notification_sounds: false,
            device_id: String::new(),
            device_label: "My Phone".to_string(),
            watched_apps: vec![
                "KDE Connect".to_string(),
                "kdeconnect".to_string(),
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
            allow_multi_scrcpy: true,
            autostart: true,
            follow_system_font: false,
            theme_mode: "system".to_string(),
            theme_preset: "cloud_blue".to_string(),
            scrcpy_window_positions: BTreeMap::new(),
            scrcpy_exe_path: String::new(),
            adb_path: String::new(),
            scrcpy_serial: String::new(),
            scrcpy_args: "--turn-screen-off --keep-active --stay-awake --no-audio --no-clipboard-autosync --window-height=1080".to_string(),
            toggle_hotkey: "Alt+.".to_string(),
            replace_same_key_toast: true,
            pin_sticky_toast_bottom: true,
            disable_animations: false,
            card_width_px: 360,
            notif_font_size_px: 12,
            folder_click_action: "reveal".to_string(),
            clip_click_action: "editor".to_string(),
            history_max_items: DEFAULT_HISTORY_MAX_ITEMS,
            history_window_x: None,
            history_window_y: None,
            history_window_w: None,
            history_window_h: None,
            syncthing_exe_path: String::new(),
            syncthing_web_url: "http://127.0.0.1:8384".to_string(),
            syncthing_home_dir: String::new(),
            syncthing_api_key: String::new(),
            auto_start_syncthing: false,
            kdeconnect_cli_path: String::new(),
            kde_builtin_enabled: false,
            kde_builtin_auto_accept: false,
            kde_builtin_device_name: "MD3 Notify".to_string(),
            kde_builtin_receive_dir: String::new(),
            kde_builtin_clipboard_sync: true,
            kde_builtin_target_id: String::new(),
            kde_runcommand_enabled: false,
            kde_runcommand_commands: default_run_command_entries(),
            kde_runcommand_presets_version: 0,
            guide_scrcpy_collapsed: false,
            guide_kde_collapsed: false,
            guide_syncthing_collapsed: false,
            settings_window_w: None,
            settings_window_h: None,
            editor_window_w: None,
            editor_window_h: None,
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
        cfg.theme_mode = crate::theme_presets::normalize_theme_mode(&cfg.theme_mode).to_string();
        cfg.theme_preset = crate::theme_presets::normalize_preset_id(&cfg.theme_preset).to_string();
        if cfg.kde_runcommand_presets_version < RUNCOMMAND_PRESETS_VERSION {
            // v2.14.0 升级：保留用户已有/改过的命令与旧预设的删除状态，只追加本次新增的默认命令。
            for preset in default_run_command_entries() {
                if LEGACY_RUNCOMMAND_KEYS.contains(&preset.key.as_str()) {
                    continue;
                }
                if !cfg
                    .kde_runcommand_commands
                    .iter()
                    .any(|existing| existing.key.trim() == preset.key)
                {
                    cfg.kde_runcommand_commands.push(preset);
                }
            }
            cfg.kde_runcommand_presets_version = RUNCOMMAND_PRESETS_VERSION;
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_notification_fields_apply_to_folder_and_apps() {
        let cfg: AppConfig = serde_json::from_str(
            r#"{"NotifDisplayMs":5000,"NotifSoundEnabled":false,"ClipDisplayMs":1800,"ClipSoundEnabled":true}"#,
        )
        .unwrap();
        assert_eq!(cfg.clip_display_ms, 1800);
        let folder = cfg.folder_source_notify_rule();
        assert_eq!(folder.display_ms, 5000);
        assert!(!folder.sound_enabled);
        let kde = cfg.resolve_app_source_notify_rule("KDE Connect");
        assert_eq!(kde.display_ms, 5000);
        assert!(!kde.sound_enabled);
        let other = cfg.resolve_app_source_notify_rule("Some Custom App");
        assert_eq!(other.display_ms, 5000);
        assert!(!other.sound_enabled);
    }

    #[test]
    fn source_rules_override_per_software_and_folder() {
        let mut cfg = AppConfig::default();
        cfg.folder_display_ms = Some(4200);
        cfg.folder_sound_enabled = Some(false);
        cfg.source_notify_rules.insert(
            "kdeconnect".into(),
            SourceNotifyRule { display_ms: 2200, sound_enabled: false, sound_preset: "system_notify".into() },
        );
        cfg.source_notify_rules.insert(
            "telegram".into(),
            SourceNotifyRule { display_ms: 3600, sound_enabled: true, sound_preset: "chime".into() },
        );
        let kde = cfg.resolve_app_source_notify_rule("KDE Connect");
        assert_eq!((kde.display_ms, kde.sound_enabled), (2200, false));
        let tg = cfg.resolve_app_source_notify_rule("TelegramMessengerLLP.TelegramDesktop");
        assert_eq!((tg.display_ms, tg.sound_enabled), (3600, true));
        let ayu = cfg.resolve_app_source_notify_rule("AyuGram");
        assert_eq!(ayu, cfg.default_source_notify_rule());
        let folder = cfg.folder_source_notify_rule();
        assert_eq!((folder.display_ms, folder.sound_enabled), (4200, false));
        assert_eq!(kde.sound_preset_id(), "system_notify");
        assert_eq!(tg.sound_preset_id(), "chime");
        let mut legacy_mute = AppConfig::default();
        legacy_mute.notif_sound_enabled = false;
        legacy_mute.notif_sound_preset = Some("chime".into());
        assert_eq!(legacy_mute.default_source_notify_rule().sound_preset_id(), "mute");
    }
}

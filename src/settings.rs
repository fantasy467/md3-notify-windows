//! 6 标签页 MD3 设置窗口的配置 ↔ Slint 字段映射。
//! 窗口本身只在点击托盘「设置」时由 `main.rs` 按需创建，本模块不持有任何 UI 实例。

use crate::config::AppConfig;
use crate::scrcpy::ScrcpyArgsState;
use crate::theme_presets;
use crate::send_to_phone;
use crate::settings_ui::{
    SettingsWindow, SyncthingDeviceItem, SyncthingFolderItem, SyncthingPendingDeviceItem,
    SyncthingPendingFolderItem, SyncthingShareItem,
};
use crate::toast::ToastSettings;
use slint::SharedString;

const CARD_POSITIONS: [&str; 4] = ["BottomRight", "BottomLeft", "TopRight", "TopCenter"];
const RENDER_DRIVERS: [&str; 8] = [
    "", "direct3d", "opengl", "opengles2", "opengles", "angle", "vulkan", "software",
];
const VIDEO_CODECS: [&str; 4] = ["", "h264", "h265", "av1"];
const AUDIO_SOURCES: [&str; 2] = ["", "mic"];
const ORIENTATIONS: [&str; 5] = ["", "0", "90", "180", "270"];
const INPUT_MODES: [&str; 4] = ["", "uhid", "aoa", "disabled"];
const SHORTCUT_MODS: [&str; 4] = ["", "lalt", "lctrl", "lsuper"];

fn index_of(options: &[&str], value: &str) -> i32 {
    let trimmed = value.trim();
    options
        .iter()
        .position(|opt| opt.eq_ignore_ascii_case(trimmed))
        .unwrap_or(0) as i32
}

fn option_at(options: &[&'static str], index: i32) -> &'static str {
    if index < 0 {
        return options[0];
    }
    options
        .get(index as usize)
        .copied()
        .unwrap_or(options[0])
}

fn parse_u64_or(text: &str, fallback: u64, min: u64) -> u64 {
    match text.trim().parse::<u64>() {
        Ok(v) if v >= min => v,
        _ => fallback,
    }
}

fn parse_i32_or(text: &str, fallback: i32, min: i32) -> i32 {
    match text.trim().parse::<i32>() {
        Ok(v) if v >= min => v,
        _ => fallback,
    }
}

fn normalize_app_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn matches_known(app: &str, needles: &[&str]) -> bool {
    let key = normalize_app_key(app);
    needles.iter().any(|n| key.contains(&normalize_app_key(n)))
}

pub fn toast_settings_from_config(cfg: &AppConfig) -> ToastSettings {
    ToastSettings {
        card_position: cfg.card_position.clone(),
        top_offset_px: cfg.top_offset_px,
        edge_offset_px: cfg.edge_offset_px,
        toast_gap_px: cfg.toast_gap_px,
        corner_radius: cfg.corner_radius,
        max_stacked_toasts: cfg.max_stacked_toasts.clamp(1, 8),
        visual_width_px: cfg.card_width_px.clamp(280, 640) as f32,
        replace_same_key_toast: cfg.replace_same_key_toast,
        pin_sticky_toast_bottom: cfg.pin_sticky_toast_bottom,
        disable_animations: cfg.disable_animations,
    }
}

/// 刷新设置页中需要实时检测的状态文字（通知权限 / KDE CLI / 右键快捷方式）
pub fn apply_runtime_status(
    window: &SettingsWindow,
    cfg: &AppConfig,
    notif_status_text: &str,
    notif_status_code: i32,
) {
    window.set_notif_status_text(SharedString::from(notif_status_text));
    window.set_notif_status_code(notif_status_code);
    let kde_status = match send_to_phone::resolve_kdeconnect_cli_with(&cfg.kdeconnect_cli_path) {
        Some(path) => format!("已检测到 CLI：{}", path.display()),
        None => "未检测到 kdeconnect-cli".to_string(),
    };
    window.set_kde_cli_status(SharedString::from(kde_status));
    let (ok, text) = send_to_phone::query_sendto_shortcut();
    window.set_sendto_status_ok(ok);
    window.set_sendto_status_text(SharedString::from(text));
}

/// 打开设置窗口时把当前配置灌入 Slint 属性（一次性、按需）。
pub fn populate_window(window: &SettingsWindow, cfg: &AppConfig, autostart: bool) {
    let st = ScrcpyArgsState::parse(&cfg.scrcpy_args);

    window.set_current_tab(0);
    window.set_primary_serial(SharedString::from(cfg.scrcpy_serial.as_str()));
    window.set_phone_scrcpy_enabled(cfg.phone_scrcpy_enabled);
    window.set_auto_open_scrcpy(cfg.auto_open_scrcpy);
    window.set_allow_multi_scrcpy(cfg.allow_multi_scrcpy);
    window.set_adb_path(SharedString::from(cfg.adb_path.as_str()));
    window.set_scrcpy_args_text(SharedString::from(cfg.scrcpy_args.as_str()));
    window.set_turn_screen_off(st.turn_screen_off);
    window.set_keep_active(st.keep_active);
    window.set_stay_awake(st.stay_awake);
    window.set_power_off_on_close(st.power_off_on_close);
    window.set_scrcpy_always_on_top(st.always_on_top);
    window.set_window_borderless(st.borderless);
    window.set_fullscreen(st.fullscreen);
    window.set_disable_screensaver(st.disable_screensaver);
    window.set_show_touches(st.show_touches);
    window.set_window_height_text(SharedString::from(st.window_height.as_str()));
    window.set_screen_off_timeout_text(SharedString::from(st.screen_off_timeout.as_str()));
    window.set_window_title_text(SharedString::from(st.window_title.as_str()));
    window.set_scrcpy_exe_path(SharedString::from(cfg.scrcpy_exe_path.as_str()));
    window.set_toggle_hotkey(SharedString::from(cfg.toggle_hotkey.as_str()));
    window.set_adb_device_labels(slint::ModelRc::new(slint::VecModel::from(Vec::<SharedString>::new())));
    window.set_adb_device_index(-1);
    window.set_adb_loading(false);
    window.set_adb_device_count(0);
    window.set_adb_status(SharedString::from("点击刷新读取已连接设备"));

    window.set_no_audio(st.no_audio);
    window.set_audio_dup(st.audio_dup);
    window.set_no_clipboard_autosync(st.no_clipboard_autosync);
    window.set_no_control(st.no_control);
    window.set_no_mouse_hover(st.no_mouse_hover);
    window.set_no_power_on(st.no_power_on);
    window.set_max_size_text(SharedString::from(st.max_size.as_str()));
    window.set_max_fps_text(SharedString::from(st.max_fps.as_str()));
    window.set_video_bit_rate(SharedString::from(st.video_bit_rate.as_str()));
    window.set_render_driver_index(index_of(&RENDER_DRIVERS, &st.render_driver));
    window.set_video_codec_index(index_of(&VIDEO_CODECS, &st.video_codec));
    window.set_audio_source_index(index_of(&AUDIO_SOURCES, &st.audio_source));
    window.set_orientation_index(index_of(&ORIENTATIONS, &st.orientation));
    window.set_keyboard_mode_index(index_of(&INPUT_MODES, &st.keyboard_mode));
    window.set_mouse_mode_index(index_of(&INPUT_MODES, &st.mouse_mode));
    window.set_shortcut_mod_index(index_of(&SHORTCUT_MODS, &st.shortcut_mod));
    window.set_extra_args(SharedString::from(st.extra_args.as_str()));

    window.set_pause_clipboard_notifications(cfg.pause_clipboard_notifications);
    window.set_pause_other_notifications(cfg.pause_other_notifications);
    window.set_mute_notification_sounds(cfg.mute_notification_sounds);
    window.set_autostart_enabled(autostart);
    window.set_follow_system_font(cfg.follow_system_font);
    window.set_system_font_option_visible(cfg!(windows));
    window.set_theme_mode_index(theme_presets::theme_mode_index(&cfg.theme_mode));
    window.set_theme_preset_index(theme_presets::preset_index(&cfg.theme_preset));
    window.set_card_position_index(index_of(&CARD_POSITIONS, &cfg.card_position));
    window.set_card_width_text(cfg.card_width_px.clamp(280, 640).to_string().into());
    window.set_corner_radius_text(cfg.corner_radius.to_string().into());
    window.set_top_offset_text(cfg.top_offset_px.to_string().into());
    window.set_edge_offset_text(cfg.edge_offset_px.to_string().into());
    window.set_clip_display_ms_text(cfg.clip_display_ms.to_string().into());
    window.set_notif_display_ms_text(cfg.notif_display_ms.to_string().into());
    window.set_max_stacked_text(cfg.max_stacked_toasts.clamp(1, 8).to_string().into());
    window.set_toast_gap_text(cfg.toast_gap_px.to_string().into());
    window.set_history_max_items_text(cfg.history_max_items.to_string().into());
    window.set_replace_same_key_toast(cfg.replace_same_key_toast);
    window.set_pin_sticky_toast_bottom(cfg.pin_sticky_toast_bottom);
    window.set_disable_animations(cfg.disable_animations);
    window.set_notif_sound_enabled(cfg.notif_sound_enabled);
    window.set_clip_sound_enabled(cfg.clip_sound_enabled);
    window.set_notif_sound_file(SharedString::from(cfg.notif_sound_file.as_str()));

    let kde = cfg.watched_apps.iter().any(|a| matches_known(a, &["kdeconnect"]));
    let tg = cfg.watched_apps.iter().any(|a| matches_known(a, &["telegram"]));
    let ayu = cfg.watched_apps.iter().any(|a| matches_known(a, &["ayu"]));
    let sync = cfg.watched_apps.iter().any(|a| matches_known(a, &["synctrayzor", "syncthing"]));
    window.set_watch_app_kde(kde);
    window.set_watch_app_telegram(tg);
    window.set_watch_app_ayu(ayu);
    window.set_watch_app_syncthing(sync);
    let extras: Vec<&str> = cfg
        .watched_apps
        .iter()
        .map(|s| s.as_str())
        .filter(|a| {
            !matches_known(a, &["kdeconnect"])
                && !matches_known(a, &["telegram"])
                && !matches_known(a, &["ayu"])
                && !matches_known(a, &["synctrayzor", "syncthing"])
        })
        .collect();
    window.set_watched_apps_text(SharedString::from(extras.join("\n")));

    window.set_watch_folders_enabled(cfg.watch_folders_enabled);
    window.set_watch_folders_include_subdirs(cfg.watch_folders_include_subdirs);
    window.set_watch_folders_text(SharedString::from(cfg.watch_folders.join("\n")));
    window.set_sync_trayzor_folder(SharedString::from(cfg.sync_trayzor_folder.as_str()));
    window.set_telegram_exe_path(SharedString::from(cfg.telegram_exe_path.as_str()));
    window.set_syncthing_exe_path(SharedString::from(cfg.syncthing_exe_path.as_str()));
    window.set_syncthing_home_dir(SharedString::from(cfg.syncthing_home_dir.as_str()));
    window.set_syncthing_web_url(SharedString::from(cfg.syncthing_web_url.as_str()));
    window.set_syncthing_api_key(SharedString::from(cfg.syncthing_api_key.as_str()));
    window.set_auto_start_syncthing(cfg.auto_start_syncthing);
    window.set_syncthing_service_status(SharedString::from("未检测"));
    window.set_syncthing_service_tone(0);
    window.set_syncthing_status_message(SharedString::from("切换到本页时自动读取 Syncthing 状态"));
    window.set_syncthing_busy(false);
    window.set_syncthing_device_id(SharedString::from(""));
    window.set_syncthing_folders(slint::ModelRc::new(slint::VecModel::from(Vec::<SyncthingFolderItem>::new())));
    window.set_syncthing_devices(slint::ModelRc::new(slint::VecModel::from(Vec::<SyncthingDeviceItem>::new())));
    window.set_syncthing_pending_devices(slint::ModelRc::new(slint::VecModel::from(Vec::<SyncthingPendingDeviceItem>::new())));
    window.set_syncthing_pending_folders(slint::ModelRc::new(slint::VecModel::from(Vec::<SyncthingPendingFolderItem>::new())));
    window.set_syncthing_share_devices(slint::ModelRc::new(slint::VecModel::from(Vec::<SyncthingShareItem>::new())));
    window.set_syncthing_folder_form_open(false);
    window.set_syncthing_folder_editing(false);
    window.set_syncthing_folder_edit_id(SharedString::from(""));
    window.set_syncthing_folder_form_title(SharedString::from("添加同步文件夹"));
    window.set_syncthing_folder_id(SharedString::from(""));
    window.set_syncthing_folder_label(SharedString::from(""));
    window.set_syncthing_folder_path(SharedString::from(""));
    window.set_syncthing_folder_type_index(0);
    window.set_syncthing_folder_fast_preset(true);
    window.set_syncthing_new_device_id(SharedString::from(""));
    window.set_syncthing_new_device_name(SharedString::from(""));
    window.set_syncthing_confirm_open(false);
    window.set_folder_click_index(if cfg.folder_click_action.eq_ignore_ascii_case("open") { 1 } else { 0 });
    window.set_clip_click_index(if cfg.clip_click_action.eq_ignore_ascii_case("copy") { 1 } else { 0 });

    window.set_device_id(SharedString::from(cfg.device_id.as_str()));
    window.set_device_label(SharedString::from(cfg.device_label.as_str()));
    window.set_send_success_ms_text(cfg.send_success_ms.to_string().into());
    window.set_send_failure_ms_text(cfg.send_failure_ms.to_string().into());
    window.set_send_show_progress_card(cfg.send_show_progress_card);
    window.set_send_pin_progress_bottom(cfg.send_pin_progress_bottom);
    window.set_send_sound_enabled(cfg.send_sound_enabled);
    window.set_kdeconnect_cli_path(SharedString::from(cfg.kdeconnect_cli_path.as_str()));

    window.set_kde_device_labels(slint::ModelRc::new(slint::VecModel::from(Vec::<SharedString>::new())));
    window.set_kde_device_index(-1);
    window.set_kde_loading(false);
    window.set_kde_status(SharedString::from("切换到本页时自动加载设备列表"));
    apply_runtime_status(window, cfg, "正在检测系统通知监听权限…", 0);
}

/// 从设置窗口读取全部字段 → 新配置（保留 `extra`、历史窗口几何等未在界面展示的字段）。
pub fn read_config(window: &SettingsWindow, base: &AppConfig) -> AppConfig {
    let mut cfg = base.clone();
    let text = |s: SharedString| s.to_string();

    cfg.scrcpy_serial = text(window.get_primary_serial()).trim().to_string();
    cfg.phone_scrcpy_enabled = window.get_phone_scrcpy_enabled();
    cfg.auto_open_scrcpy = window.get_auto_open_scrcpy();
    cfg.allow_multi_scrcpy = window.get_allow_multi_scrcpy();
    cfg.autostart = window.get_autostart_enabled();
    cfg.follow_system_font = window.get_follow_system_font();
    cfg.theme_mode = theme_presets::theme_mode_at(window.get_theme_mode_index()).to_string();
    cfg.theme_preset = theme_presets::preset_id_at(window.get_theme_preset_index()).to_string();
    cfg.scrcpy_exe_path = text(window.get_scrcpy_exe_path()).trim().to_string();
    cfg.adb_path = text(window.get_adb_path()).trim().to_string();
    cfg.toggle_hotkey = text(window.get_toggle_hotkey()).trim().to_string();

    let full_args = text(window.get_scrcpy_args_text()).trim().to_string();
    if !full_args.is_empty() && full_args != base.scrcpy_args.trim() {
        cfg.scrcpy_args = full_args;
    } else {
        let mut st = ScrcpyArgsState::parse(&cfg.scrcpy_args);
        st.turn_screen_off = window.get_turn_screen_off();
        st.keep_active = window.get_keep_active();
        st.stay_awake = window.get_stay_awake();
        st.power_off_on_close = window.get_power_off_on_close();
        st.always_on_top = window.get_scrcpy_always_on_top();
        st.borderless = window.get_window_borderless();
        st.fullscreen = window.get_fullscreen();
        st.disable_screensaver = window.get_disable_screensaver();
        st.show_touches = window.get_show_touches();
        st.window_height = text(window.get_window_height_text()).trim().to_string();
        st.screen_off_timeout = text(window.get_screen_off_timeout_text()).trim().to_string();
        st.window_title = text(window.get_window_title_text());
        st.no_audio = window.get_no_audio();
        st.audio_dup = window.get_audio_dup();
        st.no_clipboard_autosync = window.get_no_clipboard_autosync();
        st.no_control = window.get_no_control();
        st.no_mouse_hover = window.get_no_mouse_hover();
        st.no_power_on = window.get_no_power_on();
        st.max_size = text(window.get_max_size_text()).trim().to_string();
        st.max_fps = text(window.get_max_fps_text()).trim().to_string();
        st.video_bit_rate = text(window.get_video_bit_rate()).trim().to_string();
        st.render_driver = option_at(&RENDER_DRIVERS, window.get_render_driver_index()).to_string();
        st.video_codec = option_at(&VIDEO_CODECS, window.get_video_codec_index()).to_string();
        st.audio_source = option_at(&AUDIO_SOURCES, window.get_audio_source_index()).to_string();
        st.orientation = option_at(&ORIENTATIONS, window.get_orientation_index()).to_string();
        st.keyboard_mode = option_at(&INPUT_MODES, window.get_keyboard_mode_index()).to_string();
        st.mouse_mode = option_at(&INPUT_MODES, window.get_mouse_mode_index()).to_string();
        st.shortcut_mod = option_at(&SHORTCUT_MODS, window.get_shortcut_mod_index()).to_string();
        st.extra_args = text(window.get_extra_args()).trim().to_string();
        cfg.scrcpy_args = st.to_args();
    }

    cfg.pause_clipboard_notifications = window.get_pause_clipboard_notifications();
    cfg.pause_other_notifications = window.get_pause_other_notifications();
    cfg.mute_notification_sounds = window.get_mute_notification_sounds();
    cfg.card_position = option_at(&CARD_POSITIONS, window.get_card_position_index()).to_string();
    cfg.card_width_px = parse_i32_or(&text(window.get_card_width_text()), base.card_width_px, 280).clamp(280, 640);
    cfg.corner_radius = parse_i32_or(&text(window.get_corner_radius_text()), base.corner_radius, 0);
    cfg.top_offset_px = parse_i32_or(&text(window.get_top_offset_text()), base.top_offset_px, 0);
    cfg.edge_offset_px = parse_i32_or(&text(window.get_edge_offset_text()), base.edge_offset_px, 0);
    cfg.clip_display_ms = parse_u64_or(&text(window.get_clip_display_ms_text()), base.clip_display_ms, 300);
    cfg.notif_display_ms = parse_u64_or(&text(window.get_notif_display_ms_text()), base.notif_display_ms, 300);
    cfg.max_stacked_toasts = parse_u64_or(
        &text(window.get_max_stacked_text()),
        base.max_stacked_toasts as u64,
        1,
    )
    .clamp(1, 8) as usize;
    cfg.toast_gap_px = parse_i32_or(&text(window.get_toast_gap_text()), base.toast_gap_px, 0);
    cfg.history_max_items = parse_u64_or(
        &text(window.get_history_max_items_text()),
        base.history_max_items as u64,
        1,
    ) as usize;
    cfg.replace_same_key_toast = window.get_replace_same_key_toast();
    cfg.pin_sticky_toast_bottom = window.get_pin_sticky_toast_bottom();
    cfg.disable_animations = window.get_disable_animations();
    cfg.notif_sound_enabled = window.get_notif_sound_enabled();
    cfg.clip_sound_enabled = window.get_clip_sound_enabled();
    cfg.notif_sound_file = text(window.get_notif_sound_file()).trim().to_string();

    let mut watched: Vec<String> = Vec::new();
    if window.get_watch_app_kde() {
        watched.push("KDE Connect".to_string());
        watched.push("kdeconnect".to_string());
    }
    if window.get_watch_app_telegram() {
        watched.push("Telegram".to_string());
    }
    if window.get_watch_app_ayu() {
        watched.push("AyuGram".to_string());
    }
    if window.get_watch_app_syncthing() {
        watched.push("SyncTrayzor".to_string());
    }
    for line in text(window.get_watched_apps_text()).lines() {
        let item = line.trim().to_string();
        if !item.is_empty()
            && !watched
                .iter()
                .any(|w| normalize_app_key(w) == normalize_app_key(&item))
        {
            watched.push(item);
        }
    }
    cfg.watched_apps = watched;
    cfg.watch_folders_enabled = window.get_watch_folders_enabled();
    cfg.watch_folders_include_subdirs = window.get_watch_folders_include_subdirs();
    let mut folders: Vec<String> = Vec::new();
    for line in text(window.get_watch_folders_text()).lines() {
        let folder = line.trim().trim_matches('"').trim().to_string();
        if !folder.is_empty() && !folders.iter().any(|f| f.eq_ignore_ascii_case(&folder)) {
            folders.push(folder);
        }
    }
    cfg.watch_folders = folders;
    cfg.sync_trayzor_folder = text(window.get_sync_trayzor_folder()).trim().to_string();
    cfg.telegram_exe_path = text(window.get_telegram_exe_path()).trim().to_string();
    cfg.syncthing_exe_path = text(window.get_syncthing_exe_path()).trim().to_string();
    cfg.syncthing_home_dir = text(window.get_syncthing_home_dir()).trim().to_string();
    let web_url = text(window.get_syncthing_web_url()).trim().to_string();
    cfg.syncthing_web_url = if web_url.is_empty() {
        "http://127.0.0.1:8384".to_string()
    } else {
        web_url
    };
    cfg.syncthing_api_key = text(window.get_syncthing_api_key()).trim().to_string();
    cfg.auto_start_syncthing = window.get_auto_start_syncthing();
    cfg.folder_click_action = if window.get_folder_click_index() == 1 { "open" } else { "reveal" }.to_string();
    cfg.clip_click_action = if window.get_clip_click_index() == 1 { "copy" } else { "editor" }.to_string();

    cfg.device_id = text(window.get_device_id()).trim().to_string();
    let label = text(window.get_device_label()).trim().to_string();
    cfg.device_label = if label.is_empty() {
        "My Phone".to_string()
    } else {
        label
    };
    cfg.send_success_ms = parse_u64_or(&text(window.get_send_success_ms_text()), base.send_success_ms, 300);
    cfg.send_failure_ms = parse_u64_or(&text(window.get_send_failure_ms_text()), base.send_failure_ms, 300);
    cfg.send_show_progress_card = window.get_send_show_progress_card();
    cfg.send_pin_progress_bottom = window.get_send_pin_progress_bottom();
    cfg.send_sound_enabled = window.get_send_sound_enabled();
    cfg.kdeconnect_cli_path = text(window.get_kdeconnect_cli_path()).trim().to_string();

    cfg
}

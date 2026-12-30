//! 9 页面 MD3 设置窗口的配置 ↔ Slint 字段映射。
//! 窗口本身只在点击托盘「设置」时由 `main.rs` 按需创建，本模块不持有任何 UI 实例。

use crate::config::{AppConfig, SourceNotifyRule};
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
const RENDER_DRIVERS: [&str; 11] = [
    "", "direct3d", "direct3d11", "direct3d12", "opengl", "opengles2", "opengles", "angle", "vulkan", "gpu", "software",
];
const VIDEO_CODECS: [&str; 6] = ["", "h264", "h265", "av1", "vp8", "vp9"];
const AUDIO_SOURCES: [&str; 4] = ["", "output", "playback", "mic"];
const ORIENTATIONS: [&str; 9] = ["", "0", "90", "180", "270", "flip0", "flip90", "flip180", "flip270"];
const CAPTURE_ORIENTATIONS: [&str; 13] = [
    "", "0", "90", "180", "270", "flip0", "flip90", "flip180", "flip270", "@0", "@90", "@180", "@270",
];
const INPUT_MODES: [&str; 5] = ["", "sdk", "uhid", "aoa", "disabled"];
const GAMEPAD_MODES: [&str; 4] = ["", "disabled", "uhid", "aoa"];
const HWDEC_MODES: [&str; 6] = ["", "auto", "disabled", "vaapi", "d3d11va", "videotoolbox"];
const RENDER_FITS: [&str; 4] = ["", "letterbox", "stretched", "unscaled"];
const MIN_SIZE_ALIGNMENTS: [&str; 6] = ["", "1", "2", "4", "8", "16"];
const VIDEO_SOURCES: [&str; 3] = ["", "display", "camera"];
const DISPLAY_IME_POLICIES: [&str; 4] = ["", "local", "fallback", "hide"];
const AUDIO_CODECS: [&str; 5] = ["", "opus", "aac", "flac", "raw"];
const RECORD_FORMATS: [&str; 9] = ["", "mp4", "mkv", "m4a", "mka", "opus", "aac", "flac", "wav"];
const RECORD_ORIENTATIONS: [&str; 5] = ["", "0", "90", "180", "270"];
const VERBOSITIES: [&str; 6] = ["", "verbose", "debug", "info", "warn", "error"];
const PAUSE_ON_EXIT: [&str; 4] = ["", "true", "false", "if-error"];
const CAMERA_FACINGS: [&str; 4] = ["", "back", "front", "external"];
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

const SOUND_MODES: [&str; 24] = [
    "default",
    "system_notify",
    "system_message",
    "system_email",
    "chime",
    "warning",
    "error",
    "tone_ding",
    "tone_dong",
    "tone_di",
    "tone_da",
    "tone_du",
    "tone_bo",
    "tone_ling",
    "tone_jing",
    "tone_mu",
    "tone_yun",
    "tone_clear",
    "tone_soft",
    "tone_bright",
    "tone_calm",
    "tone_water",
    "tone_star",
    "mute",
];

fn sound_index_of(enabled: bool, preset: &str) -> i32 {
    if !enabled || preset == "mute" {
        return 23;
    }
    SOUND_MODES
        .iter()
        .position(|p| *p == preset)
        .map(|i| i as i32)
        .unwrap_or(0)
}

pub(crate) fn sound_mode_at(index: i32) -> &'static str {
    option_at(&SOUND_MODES, index)
}

/// 配置统一以毫秒存储；设置界面统一显示为秒（支持 2.6 这类小数，最多保留 2 位）。
fn format_ms_as_seconds(ms: u64) -> String {
    let mut s = format!("{:.2}", ms as f64 / 1000.0);
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s.is_empty() {
        "0".to_string()
    } else {
        s
    }
}

/// 设置界面输入的秒 → 配置毫秒；非法输入回退原值，低于下限钳制到下限。
fn parse_seconds_to_ms(text: &str, fallback_ms: u64, min_ms: u64) -> u64 {
    let normalized = text.trim().replace(',', ".");
    match normalized.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => {
            let ms = (v * 1000.0).round() as u64;
            ms.max(min_ms)
        }
        _ => fallback_ms,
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
        notif_font_size_px: cfg.notif_font_size_px.clamp(10, 24),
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
    window.set_txt_association_status(SharedString::from(crate::txt_association_status()));
}

/// 打开设置窗口时把当前配置灌入 Slint 属性（一次性、按需）。
pub fn populate_window(window: &SettingsWindow, cfg: &AppConfig, autostart: bool) {
    let st = ScrcpyArgsState::parse(&cfg.scrcpy_args);

    window.set_current_tab(0);
    window.set_app_version(SharedString::from(format!("v{}", env!("CARGO_PKG_VERSION"))));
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
    window.set_scrcpy_cbr(st.cbr);
    window.set_new_display_enabled(st.new_display_enabled);
    window.set_no_video(st.no_video);
    window.set_no_audio_playback(st.no_audio_playback);
    window.set_no_video_playback(st.no_video_playback);
    window.set_no_playback(st.no_playback);
    window.set_no_window(st.no_window);
    window.set_no_downsize_on_error(st.no_downsize_on_error);
    window.set_ignore_video_encoder_constraints(st.ignore_video_encoder_constraints);
    window.set_no_mipmaps(st.no_mipmaps);
    window.set_no_window_aspect_ratio_lock(st.no_window_aspect_ratio_lock);
    window.set_print_fps(st.print_fps);
    window.set_no_cleanup(st.no_cleanup);
    window.set_no_terminal_title(st.no_terminal_title);
    window.set_no_vd_destroy_content(st.no_vd_destroy_content);
    window.set_no_vd_system_decorations(st.no_vd_system_decorations);
    window.set_vd_desktop_mode(st.vd_desktop_mode);
    window.set_flex_display(st.flex_display);
    window.set_select_usb(st.select_usb);
    window.set_select_tcpip(st.select_tcpip);
    window.set_otg(st.otg);
    window.set_force_adb_forward(st.force_adb_forward);
    window.set_kill_adb_on_close(st.kill_adb_on_close);
    window.set_legacy_paste(st.legacy_paste);
    window.set_prefer_text(st.prefer_text);
    window.set_raw_key_events(st.raw_key_events);
    window.set_no_key_repeat(st.no_key_repeat);
    window.set_require_audio(st.require_audio);
    window.set_camera_torch(st.camera_torch);
    window.set_camera_high_speed(st.camera_high_speed);
    window.set_video_codec_options_text(SharedString::from(st.video_codec_options.as_str()));
    window.set_video_encoder_text(SharedString::from(st.video_encoder.as_str()));
    window.set_video_buffer_text(SharedString::from(st.video_buffer.as_str()));
    window.set_crop_text(SharedString::from(st.crop.as_str()));
    window.set_angle_text(SharedString::from(st.angle.as_str()));
    window.set_display_id_text(SharedString::from(st.display_id.as_str()));
    window.set_background_color_text(SharedString::from(st.background_color.as_str()));
    window.set_window_width_text(SharedString::from(st.window_width.as_str()));
    window.set_new_display_spec_text(SharedString::from(st.new_display_spec.as_str()));
    window.set_vd_name_text(SharedString::from(st.vd_name.as_str()));
    window.set_audio_bit_rate_text(SharedString::from(st.audio_bit_rate.as_str()));
    window.set_audio_encoder_text(SharedString::from(st.audio_encoder.as_str()));
    window.set_audio_codec_options_text(SharedString::from(st.audio_codec_options.as_str()));
    window.set_audio_buffer_text(SharedString::from(st.audio_buffer.as_str()));
    window.set_audio_output_buffer_text(SharedString::from(st.audio_output_buffer.as_str()));
    window.set_mouse_bind_text(SharedString::from(st.mouse_bind.as_str()));
    window.set_start_app_text(SharedString::from(st.start_app.as_str()));
    window.set_push_target_text(SharedString::from(st.push_target.as_str()));
    window.set_port_text(SharedString::from(st.port.as_str()));
    window.set_tunnel_host_text(SharedString::from(st.tunnel_host.as_str()));
    window.set_tunnel_port_text(SharedString::from(st.tunnel_port.as_str()));
    window.set_time_limit_text(SharedString::from(st.time_limit.as_str()));
    window.set_tcpip_text(SharedString::from(st.tcpip.as_str()));
    window.set_record_path_text(SharedString::from(st.record_path.as_str()));
    window.set_camera_id_text(SharedString::from(st.camera_id.as_str()));
    window.set_camera_size_text(SharedString::from(st.camera_size.as_str()));
    window.set_camera_fps_text(SharedString::from(st.camera_fps.as_str()));
    window.set_camera_ar_text(SharedString::from(st.camera_ar.as_str()));
    window.set_camera_zoom_text(SharedString::from(st.camera_zoom.as_str()));
    window.set_hwdec_index(index_of(&HWDEC_MODES, &st.hwdec));
    window.set_render_fit_index(index_of(&RENDER_FITS, &st.render_fit));
    window.set_min_size_alignment_index(index_of(&MIN_SIZE_ALIGNMENTS, &st.min_size_alignment));
    window.set_capture_orientation_index(index_of(&CAPTURE_ORIENTATIONS, &st.capture_orientation));
    window.set_display_ime_policy_index(index_of(&DISPLAY_IME_POLICIES, &st.display_ime_policy));
    window.set_video_source_index(index_of(&VIDEO_SOURCES, &st.video_source));
    window.set_audio_codec_index(index_of(&AUDIO_CODECS, &st.audio_codec));
    window.set_gamepad_mode_index(index_of(&GAMEPAD_MODES, &st.gamepad_mode));
    window.set_verbosity_index(index_of(&VERBOSITIES, &st.verbosity));
    window.set_pause_on_exit_index(index_of(&PAUSE_ON_EXIT, &st.pause_on_exit));
    window.set_record_format_index(index_of(&RECORD_FORMATS, &st.record_format));
    window.set_record_orientation_index(index_of(&RECORD_ORIENTATIONS, &st.record_orientation));
    window.set_camera_facing_index(index_of(&CAMERA_FACINGS, &st.camera_facing));

    window.set_clip_notifications_enabled(!cfg.pause_clipboard_notifications);
    window.set_other_notifications_enabled(!cfg.pause_other_notifications);
    window.set_mute_notification_sounds(cfg.mute_notification_sounds);
    window.set_autostart_enabled(autostart);
    window.set_follow_system_font(cfg.follow_system_font);
    window.set_system_font_option_visible(cfg!(windows));
    window.set_theme_mode_index(theme_presets::theme_mode_index(&cfg.theme_mode));
    window.set_theme_preset_index(theme_presets::preset_index(&cfg.theme_preset));
    window.set_card_position_index(index_of(&CARD_POSITIONS, &cfg.card_position));
    window.set_card_width_text(cfg.card_width_px.clamp(280, 640).to_string().into());
    window.set_notif_font_size_text(cfg.notif_font_size_px.clamp(10, 24).to_string().into());
    window.set_corner_radius_text(cfg.corner_radius.to_string().into());
    window.set_top_offset_text(cfg.top_offset_px.to_string().into());
    window.set_edge_offset_text(cfg.edge_offset_px.to_string().into());
    window.set_clip_display_ms_text(format_ms_as_seconds(cfg.clip_display_ms).into());
    window.set_notif_display_ms_text(format_ms_as_seconds(cfg.notif_display_ms).into());
    window.set_max_stacked_text(cfg.max_stacked_toasts.clamp(1, 8).to_string().into());
    window.set_toast_gap_text(cfg.toast_gap_px.to_string().into());
    window.set_history_max_items_text(cfg.history_max_items.to_string().into());
    window.set_replace_same_key_toast(cfg.replace_same_key_toast);
    window.set_pin_sticky_toast_bottom(cfg.pin_sticky_toast_bottom);
    window.set_disable_animations(cfg.disable_animations);
    let default_rule = cfg.default_source_notify_rule();
    window.set_notif_sound_index(sound_index_of(
        default_rule.sound_enabled,
        default_rule.sound_preset_id(),
    ));
    window.set_clip_sound_index(sound_index_of(
        cfg.clip_sound_enabled,
        &cfg.clip_sound_preset_id(),
    ));
    window.set_notif_sound_file(SharedString::from(cfg.notif_sound_file.as_str()));
    let folder_rule = cfg.folder_source_notify_rule();
    window.set_folder_display_ms_text(format_ms_as_seconds(folder_rule.display_ms).into());
    window.set_folder_sound_index(sound_index_of(
        folder_rule.sound_enabled,
        folder_rule.sound_preset_id(),
    ));
    let kde_rule = cfg.app_source_notify_rule_by_key("kdeconnect");
    window.set_kde_display_ms_text(format_ms_as_seconds(kde_rule.display_ms).into());
    window.set_kde_sound_index(sound_index_of(kde_rule.sound_enabled, kde_rule.sound_preset_id()));
    let tg_rule = cfg.app_source_notify_rule_by_key("telegram");
    window.set_telegram_display_ms_text(format_ms_as_seconds(tg_rule.display_ms).into());
    window.set_telegram_sound_index(sound_index_of(tg_rule.sound_enabled, tg_rule.sound_preset_id()));
    let ayu_rule = cfg.app_source_notify_rule_by_key("ayugram");
    window.set_ayu_display_ms_text(format_ms_as_seconds(ayu_rule.display_ms).into());
    window.set_ayu_sound_index(sound_index_of(ayu_rule.sound_enabled, ayu_rule.sound_preset_id()));
    let sync_rule = cfg.app_source_notify_rule_by_key("synctrayzor");
    window.set_synctrayzor_display_ms_text(format_ms_as_seconds(sync_rule.display_ms).into());
    window.set_synctrayzor_sound_index(sound_index_of(sync_rule.sound_enabled, sync_rule.sound_preset_id()));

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
    window.set_clip_click_index(if cfg.clip_click_action.eq_ignore_ascii_case("copy") {
        1
    } else if cfg.clip_click_action.eq_ignore_ascii_case("txt") {
        2
    } else {
        0
    });

    window.set_device_id(SharedString::from(cfg.device_id.as_str()));
    window.set_device_label(SharedString::from(cfg.device_label.as_str()));
    window.set_send_success_ms_text(format_ms_as_seconds(cfg.send_success_ms).into());
    window.set_send_failure_ms_text(format_ms_as_seconds(cfg.send_failure_ms).into());
    window.set_send_show_progress_card(cfg.send_show_progress_card);
    window.set_send_pin_progress_bottom(cfg.send_pin_progress_bottom);
    window.set_send_notify_enabled(cfg.send_notify_enabled);
    window.set_send_sound_index(sound_index_of(
        cfg.send_sound_enabled,
        &cfg.send_sound_preset_id(),
    ));
    window.set_kdeconnect_cli_path(SharedString::from(cfg.kdeconnect_cli_path.as_str()));
    window.set_kde_builtin_enabled(cfg.kde_builtin_enabled);
    window.set_kde_builtin_auto_accept(cfg.kde_builtin_auto_accept);
    window.set_kde_builtin_device_name(SharedString::from(cfg.kde_builtin_device_name.as_str()));
    window.set_kde_builtin_receive_dir(SharedString::from(cfg.kde_builtin_receive_dir.as_str()));
    window.set_kde_builtin_clipboard_sync(cfg.kde_builtin_clipboard_sync);
    window.set_kde_builtin_target_id(SharedString::from(cfg.kde_builtin_target_id.as_str()));
    window.set_kde_runcommand_enabled(cfg.kde_runcommand_enabled);
    window.set_kde_runcommand_commands_text(SharedString::from(crate::config::run_commands_to_text(
        &cfg.kde_runcommand_commands,
    )));
    window.set_guide_scrcpy_collapsed(cfg.guide_scrcpy_collapsed);
    window.set_guide_kde_collapsed(cfg.guide_kde_collapsed);
    window.set_guide_syncthing_collapsed(cfg.guide_syncthing_collapsed);

    window.set_kde_device_labels(slint::ModelRc::new(slint::VecModel::from(Vec::<SharedString>::new())));
    window.set_kde_device_index(-1);
    window.set_kde_loading(false);
    window.set_kde_status(SharedString::from("切换到本页时自动加载设备列表"));
    window.set_kde_status_short(SharedString::from("未加载"));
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
        st.cbr = window.get_scrcpy_cbr();
        st.new_display_enabled = window.get_new_display_enabled();
        st.no_video = window.get_no_video();
        st.no_audio_playback = window.get_no_audio_playback();
        st.no_video_playback = window.get_no_video_playback();
        st.no_playback = window.get_no_playback();
        st.no_window = window.get_no_window();
        st.no_downsize_on_error = window.get_no_downsize_on_error();
        st.ignore_video_encoder_constraints = window.get_ignore_video_encoder_constraints();
        st.no_mipmaps = window.get_no_mipmaps();
        st.no_window_aspect_ratio_lock = window.get_no_window_aspect_ratio_lock();
        st.print_fps = window.get_print_fps();
        st.no_cleanup = window.get_no_cleanup();
        st.no_terminal_title = window.get_no_terminal_title();
        st.no_vd_destroy_content = window.get_no_vd_destroy_content();
        st.no_vd_system_decorations = window.get_no_vd_system_decorations();
        st.vd_desktop_mode = window.get_vd_desktop_mode();
        st.flex_display = window.get_flex_display();
        st.select_usb = window.get_select_usb();
        st.select_tcpip = window.get_select_tcpip();
        st.otg = window.get_otg();
        st.force_adb_forward = window.get_force_adb_forward();
        st.kill_adb_on_close = window.get_kill_adb_on_close();
        st.legacy_paste = window.get_legacy_paste();
        st.prefer_text = window.get_prefer_text();
        st.raw_key_events = window.get_raw_key_events();
        st.no_key_repeat = window.get_no_key_repeat();
        st.require_audio = window.get_require_audio();
        st.camera_torch = window.get_camera_torch();
        st.camera_high_speed = window.get_camera_high_speed();
        st.video_codec_options = text(window.get_video_codec_options_text()).trim().to_string();
        st.video_encoder = text(window.get_video_encoder_text()).trim().to_string();
        st.video_buffer = text(window.get_video_buffer_text()).trim().to_string();
        st.crop = text(window.get_crop_text()).trim().to_string();
        st.angle = text(window.get_angle_text()).trim().to_string();
        st.display_id = text(window.get_display_id_text()).trim().to_string();
        st.background_color = text(window.get_background_color_text()).trim().to_string();
        st.window_width = text(window.get_window_width_text()).trim().to_string();
        st.new_display_spec = text(window.get_new_display_spec_text()).trim().to_string();
        st.vd_name = text(window.get_vd_name_text()).trim().to_string();
        st.audio_bit_rate = text(window.get_audio_bit_rate_text()).trim().to_string();
        st.audio_encoder = text(window.get_audio_encoder_text()).trim().to_string();
        st.audio_codec_options = text(window.get_audio_codec_options_text()).trim().to_string();
        st.audio_buffer = text(window.get_audio_buffer_text()).trim().to_string();
        st.audio_output_buffer = text(window.get_audio_output_buffer_text()).trim().to_string();
        st.mouse_bind = text(window.get_mouse_bind_text()).trim().to_string();
        st.start_app = text(window.get_start_app_text()).trim().to_string();
        st.push_target = text(window.get_push_target_text()).trim().to_string();
        st.port = text(window.get_port_text()).trim().to_string();
        st.tunnel_host = text(window.get_tunnel_host_text()).trim().to_string();
        st.tunnel_port = text(window.get_tunnel_port_text()).trim().to_string();
        st.time_limit = text(window.get_time_limit_text()).trim().to_string();
        st.tcpip = text(window.get_tcpip_text()).trim().to_string();
        st.record_path = text(window.get_record_path_text()).trim().to_string();
        st.camera_id = text(window.get_camera_id_text()).trim().to_string();
        st.camera_size = text(window.get_camera_size_text()).trim().to_string();
        st.camera_fps = text(window.get_camera_fps_text()).trim().to_string();
        st.camera_ar = text(window.get_camera_ar_text()).trim().to_string();
        st.camera_zoom = text(window.get_camera_zoom_text()).trim().to_string();
        st.hwdec = option_at(&HWDEC_MODES, window.get_hwdec_index()).to_string();
        st.render_fit = option_at(&RENDER_FITS, window.get_render_fit_index()).to_string();
        st.min_size_alignment = option_at(&MIN_SIZE_ALIGNMENTS, window.get_min_size_alignment_index()).to_string();
        st.capture_orientation = option_at(&CAPTURE_ORIENTATIONS, window.get_capture_orientation_index()).to_string();
        st.display_ime_policy = option_at(&DISPLAY_IME_POLICIES, window.get_display_ime_policy_index()).to_string();
        st.video_source = option_at(&VIDEO_SOURCES, window.get_video_source_index()).to_string();
        st.audio_codec = option_at(&AUDIO_CODECS, window.get_audio_codec_index()).to_string();
        st.gamepad_mode = option_at(&GAMEPAD_MODES, window.get_gamepad_mode_index()).to_string();
        st.verbosity = option_at(&VERBOSITIES, window.get_verbosity_index()).to_string();
        st.pause_on_exit = option_at(&PAUSE_ON_EXIT, window.get_pause_on_exit_index()).to_string();
        st.record_format = option_at(&RECORD_FORMATS, window.get_record_format_index()).to_string();
        st.record_orientation = option_at(&RECORD_ORIENTATIONS, window.get_record_orientation_index()).to_string();
        st.camera_facing = option_at(&CAMERA_FACINGS, window.get_camera_facing_index()).to_string();
        cfg.scrcpy_args = st.to_args();
    }

    cfg.pause_clipboard_notifications = !window.get_clip_notifications_enabled();
    cfg.pause_other_notifications = !window.get_other_notifications_enabled();
    cfg.mute_notification_sounds = window.get_mute_notification_sounds();
    cfg.card_position = option_at(&CARD_POSITIONS, window.get_card_position_index()).to_string();
    cfg.card_width_px = parse_i32_or(&text(window.get_card_width_text()), base.card_width_px, 280).clamp(280, 640);
    cfg.notif_font_size_px =
        parse_i32_or(&text(window.get_notif_font_size_text()), base.notif_font_size_px, 12)
            .clamp(10, 24);
    cfg.corner_radius = parse_i32_or(&text(window.get_corner_radius_text()), base.corner_radius, 0);
    cfg.top_offset_px = parse_i32_or(&text(window.get_top_offset_text()), base.top_offset_px, 0);
    cfg.edge_offset_px = parse_i32_or(&text(window.get_edge_offset_text()), base.edge_offset_px, 0);
    cfg.clip_display_ms = parse_seconds_to_ms(&text(window.get_clip_display_ms_text()), base.clip_display_ms, 300);
    cfg.notif_display_ms = parse_seconds_to_ms(&text(window.get_notif_display_ms_text()), base.notif_display_ms, 300);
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
    let notif_mode = sound_mode_at(window.get_notif_sound_index());
    cfg.notif_sound_enabled = notif_mode != "mute";
    cfg.notif_sound_preset = Some(notif_mode.to_string());
    let clip_mode = sound_mode_at(window.get_clip_sound_index());
    cfg.clip_sound_enabled = clip_mode != "mute";
    cfg.clip_sound_preset = Some(clip_mode.to_string());
    cfg.notif_sound_file = text(window.get_notif_sound_file()).trim().to_string();
    cfg.folder_display_ms = Some(parse_seconds_to_ms(
        &text(window.get_folder_display_ms_text()),
        cfg.notif_display_ms,
        300,
    ));
    let folder_mode = sound_mode_at(window.get_folder_sound_index());
    cfg.folder_sound_enabled = Some(folder_mode != "mute");
    cfg.folder_sound_preset = Some(folder_mode.to_string());
    let mut rules = cfg.source_notify_rules.clone();
    let app_rules = [
        (
            "kdeconnect",
            text(window.get_kde_display_ms_text()),
            window.get_kde_sound_index(),
        ),
        (
            "telegram",
            text(window.get_telegram_display_ms_text()),
            window.get_telegram_sound_index(),
        ),
        (
            "ayugram",
            text(window.get_ayu_display_ms_text()),
            window.get_ayu_sound_index(),
        ),
        (
            "synctrayzor",
            text(window.get_synctrayzor_display_ms_text()),
            window.get_synctrayzor_sound_index(),
        ),
    ];
    for (key, sec_text, sound_index) in app_rules {
        let existing = rules.get(key).cloned().unwrap_or_default();
        let mode = sound_mode_at(sound_index);
        rules.insert(
            key.to_string(),
            SourceNotifyRule {
                display_ms: parse_seconds_to_ms(&sec_text, existing.display_ms, 300),
                sound_enabled: mode != "mute",
                sound_preset: mode.to_string(),
            },
        );
    }
    cfg.source_notify_rules = rules;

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
    cfg.clip_click_action = match window.get_clip_click_index() {
        1 => "copy",
        2 => "txt",
        _ => "editor",
    }
    .to_string();

    cfg.device_id = text(window.get_device_id()).trim().to_string();
    let label = text(window.get_device_label()).trim().to_string();
    cfg.device_label = if label.is_empty() {
        "My Phone".to_string()
    } else {
        label
    };
    cfg.send_success_ms = parse_seconds_to_ms(&text(window.get_send_success_ms_text()), base.send_success_ms, 300);
    cfg.send_failure_ms = parse_seconds_to_ms(&text(window.get_send_failure_ms_text()), base.send_failure_ms, 300);
    cfg.send_show_progress_card = window.get_send_show_progress_card();
    cfg.send_pin_progress_bottom = window.get_send_pin_progress_bottom();
    cfg.send_notify_enabled = window.get_send_notify_enabled();
    let send_mode = sound_mode_at(window.get_send_sound_index());
    cfg.send_sound_enabled = send_mode != "mute";
    cfg.send_sound_preset = Some(send_mode.to_string());
    cfg.kdeconnect_cli_path = text(window.get_kdeconnect_cli_path()).trim().to_string();
    cfg.kde_builtin_enabled = window.get_kde_builtin_enabled();
    cfg.kde_builtin_auto_accept = window.get_kde_builtin_auto_accept();
    cfg.kde_builtin_device_name = if text(window.get_kde_builtin_device_name()).trim().is_empty() {
        "MD3 Notify".to_string()
    } else {
        text(window.get_kde_builtin_device_name()).trim().to_string()
    };
    cfg.kde_builtin_receive_dir = text(window.get_kde_builtin_receive_dir()).trim().to_string();
    cfg.kde_builtin_clipboard_sync = window.get_kde_builtin_clipboard_sync();
    cfg.kde_builtin_target_id = text(window.get_kde_builtin_target_id()).trim().to_string();
    cfg.kde_runcommand_enabled = window.get_kde_runcommand_enabled();
    cfg.kde_runcommand_commands = crate::config::parse_run_commands_text(
        &text(window.get_kde_runcommand_commands_text()),
        &base.kde_runcommand_commands,
    );

    cfg
}

//! 隔离的 Windows 系统界面字体解析模块。
//!
//! 仅在 `FollowSystemFont == true` 且运行于 Windows 时，于应用启动阶段执行一次并缓存：
//! 1) `SystemParametersInfoW(SPI_GETNONCLIENTMETRICS).lfMessageFont.lfFaceName`（仅 API 失败才回退
//!    `HKCU\Control Panel\Desktop\WindowMetrics\MessageFont` REG_BINARY LOGFONTW 偏移 28 起的 UTF-16LE）；
//! 2) 用 DirectWrite `IDWriteFactory::GetSystemFontCollection` 遍历系统字体，同时比对**所有本地化名称表**
//!    （含 zh-CN / zh-TW / en-US / 当前系统 locale，并兼容 noMeiryoUI 写入的 GDI 面名样式后缀）；
//! 3) 命中后同时提取 typographic Family Name 的 en-US 英文名与本地化名，**优先注入 en-US 英文名**给 Slint；
//! 4) 在 `md3_config.json` 同级目录写入带时间戳的完整诊断日志 `system_font.log`（同时 stdout 一行）；
//! 5) 解析失败/为空/未匹配时静默回退应用默认字体（空字符串），不阻塞启动。
//!
//! 本模块的结果只在启动时计算一次，渲染帧/组件不会重复查询或读取注册表。

use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFontResolution {
    pub enabled: bool,
    pub raw_logfont_face: String,
    pub matched_en_us: String,
    pub matched_localized: String,
    pub resolved_family: String,
    pub fallback_used: bool,
    pub reason: &'static str,
    pub font_source: &'static str,
    pub config_follow_system_font: bool,
    pub config_file_value: String,
}

impl Default for SystemFontResolution {
    fn default() -> Self {
        Self {
            enabled: false,
            raw_logfont_face: String::new(),
            matched_en_us: String::new(),
            matched_localized: String::new(),
            resolved_family: String::new(),
            fallback_used: false,
            reason: "disabled",
            font_source: "none",
            config_follow_system_font: false,
            config_file_value: String::new(),
        }
    }
}

static RESOLUTION: OnceLock<SystemFontResolution> = OnceLock::new();

/// 应用启动阶段调用一次；后续调用直接返回缓存结果，不重复读取系统字体或追加诊断日志。
/// `enabled` 为 AppConfig 实际反序列化得到的 `FollowSystemFont` 值；`base_dir` 用于在配置同级写 `system_font.log`。
pub fn initialize(enabled: bool, base_dir: &Path) -> &'static SystemFontResolution {
    RESOLUTION.get_or_init(|| {
        let config_file_value = read_config_file_follow_system_font(base_dir);
        let resolution = resolve(enabled, config_file_value);
        emit_diagnostic_log(&resolution, base_dir);
        resolution
    })
}

/// 供 `Theme.font-family` 注入的最终字体族；关闭 / 失败 / 非 Windows 时为空字符串（Slint 默认字体）。
pub fn font_family() -> String {
    RESOLUTION
        .get()
        .map(|r| r.resolved_family.clone())
        .unwrap_or_default()
}

fn read_config_file_follow_system_font(base_dir: &Path) -> String {
    let path = base_dir.join("md3_config.json");
    let raw = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => return "read_error".to_string(),
    };
    let value: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return "parse_error".to_string(),
    };
    // 只检查规范键 FollowSystemFont（PascalCase）；额外探测常见错误大小写便于定位字段名/反序列化问题
    if let Some(v) = value.get("FollowSystemFont") {
        return format!("FollowSystemFont={v}");
    }
    if let Some(v) = value.get("follow_system_font") {
        return format!("follow_system_font={v}");
    }
    if let Some(v) = value.get("followSystemFont") {
        return format!("followSystemFont={v}");
    }
    "FollowSystemFont=absent".to_string()
}

fn fallback(
    enabled: bool,
    raw: &str,
    matched_en_us: &str,
    matched_localized: &str,
    fallback_used: bool,
    reason: &'static str,
    font_source: &'static str,
    config_file_value: String,
) -> SystemFontResolution {
    SystemFontResolution {
        enabled,
        raw_logfont_face: raw.to_string(),
        matched_en_us: matched_en_us.to_string(),
        matched_localized: matched_localized.to_string(),
        resolved_family: String::new(),
        fallback_used,
        reason,
        font_source,
        config_follow_system_font: enabled,
        config_file_value,
    }
}

fn resolve(enabled: bool, config_file_value: String) -> SystemFontResolution {
    if !enabled {
        return fallback(
            false,
            "",
            "",
            "",
            false,
            "disabled",
            "none",
            config_file_value,
        );
    }
    #[cfg(not(windows))]
    {
        fallback(
            true,
            "",
            "",
            "",
            true,
            "non_windows",
            "none",
            config_file_value,
        )
    }
    #[cfg(windows)]
    {
        resolve_windows(enabled, config_file_value)
    }
}

#[cfg(windows)]
fn resolve_windows(enabled: bool, config_file_value: String) -> SystemFontResolution {
    let mut font_source = "spi";
    let raw = match read_spi_message_face() {
        Ok(face) => {
            let trimmed = face.trim().trim_matches('\0').trim();
            if trimmed.is_empty() {
                // API 调用成功但面名为空：不读注册表，直接静默回退默认字体
                return fallback(
                    enabled,
                    "",
                    "",
                    "",
                    true,
                    "api_failed",
                    font_source,
                    config_file_value,
                );
            }
            trimmed.to_string()
        }
        Err(()) => {
            font_source = "registry";
            match read_registry_message_face() {
                Some(face) if !face.trim().is_empty() => face.trim().to_string(),
                _ => {
                    return fallback(
                        enabled,
                        "",
                        "",
                        "",
                        true,
                        "api_failed",
                        font_source,
                        config_file_value,
                    );
                }
            }
        }
    };

    match resolve_with_directwrite(&raw) {
        Ok(Some(m)) => {
            // 关键：优先返回 typographic Family Name 的 en-US 英文名（Slint/Fontique 最稳定可命中）；
            // 仅当字体没有 en-US 条目时才退回本地化名。
            let resolved = if !m.en_us.trim().is_empty() {
                m.en_us.clone()
            } else {
                m.localized.clone()
            };
            if resolved.trim().is_empty() {
                return fallback(
                    enabled,
                    &raw,
                    &m.en_us,
                    &m.localized,
                    true,
                    "not_found",
                    font_source,
                    config_file_value,
                );
            }
            SystemFontResolution {
                enabled: true,
                raw_logfont_face: raw,
                matched_en_us: m.en_us,
                matched_localized: m.localized,
                resolved_family: resolved,
                fallback_used: false,
                reason: "ok",
                font_source,
                config_follow_system_font: enabled,
                config_file_value,
            }
        }
        Ok(None) => fallback(
            enabled,
            &raw,
            "",
            "",
            true,
            "not_found",
            font_source,
            config_file_value,
        ),
        Err(_) => fallback(
            enabled,
            &raw,
            "",
            "",
            true,
            "api_failed",
            font_source,
            config_file_value,
        ),
    }
}

#[cfg(windows)]
fn decode_utf16_until_nul(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
        .trim()
        .trim_matches('\0')
        .trim()
        .to_string()
}

/// 首选 API：SystemParametersInfoW(SPI_GETNONCLIENTMETRICS)，正确初始化 NONCLIENTMETRICSW.cbSize。
#[cfg(windows)]
fn read_spi_message_face() -> Result<String, ()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        SystemParametersInfoW,
    };
    unsafe {
        let mut ncm: NONCLIENTMETRICSW = std::mem::zeroed();
        ncm.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            ncm.cbSize,
            Some(&mut ncm as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if ok.is_err() {
            return Err(());
        }
        Ok(decode_utf16_until_nul(&ncm.lfMessageFont.lfFaceName))
    }
}

/// 仅在 SPI 失败时退化读取注册表 `MessageFont`（LOGFONTW 字节偏移 28 起为 lfFaceName UTF-16LE）。
#[cfg(windows)]
fn read_registry_message_face() -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::core::w;

    const FACE_OFFSET: usize = 28;
    const FACE_BYTES: usize = 64;
    let mut buf = [0u8; 128];
    let mut size = buf.len() as u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Desktop\\WindowMetrics"),
            w!("MessageFont"),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if res != ERROR_SUCCESS || size < 30 {
        return None;
    }
    let len = (size as usize).min(buf.len());
    let slice = &buf[..len];
    let end = (FACE_OFFSET + FACE_BYTES).min(slice.len());
    if slice.len() < FACE_OFFSET + 2 {
        return None;
    }
    let mut units = Vec::with_capacity((end - FACE_OFFSET) / 2);
    for pair in slice[FACE_OFFSET..end].chunks_exact(2) {
        let unit = u16::from_le_bytes([pair[0], pair[1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    let face = String::from_utf16_lossy(&units)
        .trim()
        .trim_matches('\0')
        .trim()
        .to_string();
    if face.is_empty() { None } else { Some(face) }
}

#[cfg(windows)]
mod directwrite_resolve {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection,
        IDWriteLocalizedStrings,
    };

    #[derive(Debug, Clone, Default)]
    pub struct DirectWriteMatch {
        pub en_us: String,
        pub localized: String,
    }

    fn current_system_locale() -> String {
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
        if len > 1 {
            let n = (len as usize - 1).min(buf.len());
            return String::from_utf16_lossy(&buf[..n]);
        }
        "en-US".to_string()
    }

    fn localized_string(list: &IDWriteLocalizedStrings, index: u32) -> Option<String> {
        let len = unsafe { list.GetStringLength(index).ok()? } as usize;
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len + 1];
        unsafe { list.GetString(index, &mut buf).ok()? };
        let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    fn localized_locale(list: &IDWriteLocalizedStrings, index: u32) -> String {
        let Ok(len) = (unsafe { list.GetLocaleNameLength(index) }) else {
            return String::new();
        };
        let len = len as usize;
        if len == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len + 1];
        if unsafe { list.GetLocaleName(index, &mut buf) }.is_err() {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len]).trim().to_string()
    }

    fn strip_gdi_style_suffix(face: &str) -> String {
        const STYLE_SUFFIXES: &[&str] = &[
            "ExtraBold",
            "SemiBold",
            "Semibold",
            "DemiBold",
            "UltraBold",
            "ExtraLight",
            "SemiLight",
            "UltraLight",
            "Semilight",
            "Semi Light",
            "Extra Bold",
            "Semi Bold",
            "Regular",
            "Normal",
            "Medium",
            "Bold",
            "Heavy",
            "Black",
            "Light",
            "Thin",
            "Italic",
            "Oblique",
        ];
        let mut current = face.trim().trim_start_matches('@').trim().to_string();
        loop {
            let lower = current.to_lowercase();
            let mut changed = false;
            for suffix in STYLE_SUFFIXES {
                let tail = format!(" {}", suffix.to_lowercase());
                if lower.ends_with(&tail) && current.len() > suffix.len() + 1 {
                    let cut = current.len() - (suffix.len() + 1);
                    current = current[..cut].trim().to_string();
                    changed = true;
                    break;
                }
            }
            if !changed {
                break;
            }
        }
        current
    }

    fn normalize_loose(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect()
    }

    /// 将 GDI LOGFONT 面名（含样式后缀）与 DirectWrite 所有本地化 Family Name 逐一比对。
    fn score_match(raw: &str, entries: &[(String, String)]) -> u32 {
        let raw_trim = raw.trim().trim_start_matches('@').trim();
        let raw_lower = raw_trim.to_lowercase();
        let raw_base = strip_gdi_style_suffix(raw_trim);
        let raw_base_lower = raw_base.to_lowercase();
        let raw_loose = normalize_loose(raw_trim);
        let raw_base_loose = normalize_loose(&raw_base);
        let mut best = 0u32;
        for (_, name) in entries {
            let name_lower = name.trim().to_lowercase();
            if name_lower.is_empty() {
                continue;
            }
            let mut score = 0u32;
            if name_lower == raw_lower {
                score = 100;
            } else if !raw_base_lower.is_empty() && name_lower == raw_base_lower {
                score = 95;
            } else if normalize_loose(name) == raw_loose {
                score = 90;
            } else if !raw_base_loose.is_empty() && normalize_loose(name) == raw_base_loose {
                score = 85;
            } else if raw_lower.starts_with(&name_lower)
                && raw_lower.as_bytes().get(name_lower.len()) == Some(&b' ')
            {
                // GDI 面名 = DirectWrite 族名 + 未列出的样式后缀 / 本地化后缀
                score = 75;
            }
            if score > best {
                best = score;
            }
        }
        best
    }

    fn find_locale_exact(entries: &[(String, String)], want: &str) -> Option<String> {
        entries
            .iter()
            .find(|(locale, _)| locale.eq_ignore_ascii_case(want))
            .map(|(_, name)| name.clone())
    }

    fn find_locale_language(entries: &[(String, String)], prefix: &str) -> Option<String> {
        let p = prefix.to_lowercase();
        entries
            .iter()
            .find(|(locale, _)| {
                let l = locale.to_lowercase();
                l == p || l.starts_with(&format!("{p}-")) || l.starts_with(&format!("{p}_"))
            })
            .map(|(_, name)| name.clone())
    }

    fn extract_names(entries: &[(String, String)], system_locale: &str) -> DirectWriteMatch {
        // en-US 英文 Family Name（无精确条目时退回 en 语言条目，再返回空）
        let en_us = find_locale_exact(entries, "en-US")
            .or_else(|| find_locale_language(entries, "en"))
            .unwrap_or_default();
        // 本地化名称：优先非英文的当前系统 locale，其次 zh-CN / zh-TW / 其它非 en-US 本地化名；
        // 若系统 locale 本身是 en-US，则 matched_localized 仍优先取该字体的中文/本地化名称，
        // 只有字体确实没有非英文条目时才与 en-US 相同。
        let current_is_english = system_locale.to_lowercase().starts_with("en");
        let localized = (if !current_is_english {
            find_locale_exact(entries, system_locale)
                .or_else(|| find_locale_language(entries, system_locale))
        } else {
            None
        })
        .or_else(|| find_locale_exact(entries, "zh-CN"))
        .or_else(|| find_locale_language(entries, "zh"))
        .or_else(|| {
            entries
                .iter()
                .find(|(locale, _)| !locale.to_lowercase().starts_with("en"))
                .map(|(_, name)| name.clone())
        })
        .or_else(|| entries.first().map(|(_, name)| name.clone()))
        .unwrap_or_default();
        DirectWriteMatch { en_us, localized }
    }

    /// DirectWrite 校验并解析出 typographic Family Name 的 en-US 与本地化名称。
    pub fn resolve(raw: &str) -> windows::core::Result<Option<DirectWriteMatch>> {
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let mut collection_opt: Option<IDWriteFontCollection> = None;
        unsafe {
            factory.GetSystemFontCollection(&mut collection_opt, false)?;
        }
        let Some(collection) = collection_opt else {
            return Ok(None);
        };
        let count = unsafe { collection.GetFontFamilyCount() };
        let system_locale = current_system_locale();
        let mut best: Option<(u32, DirectWriteMatch)> = None;
        for idx in 0..count {
            let Ok(family) = (unsafe { collection.GetFontFamily(idx) }) else {
                continue;
            };
            let Ok(names) = (unsafe { family.GetFamilyNames() }) else {
                continue;
            };
            let name_count = unsafe { names.GetCount() };
            let mut entries: Vec<(String, String)> = Vec::with_capacity(name_count as usize);
            for i in 0..name_count {
                if let Some(name) = localized_string(&names, i) {
                    entries.push((localized_locale(&names, i), name));
                }
            }
            if entries.is_empty() {
                continue;
            }
            let score = score_match(raw, &entries);
            if score == 0 {
                continue;
            }
            let improve = best.as_ref().map(|(s, _)| score > *s).unwrap_or(true);
            if improve {
                let m = extract_names(&entries, &system_locale);
                if !m.en_us.is_empty() || !m.localized.is_empty() {
                    best = Some((score, m));
                }
            }
            if score >= 100 {
                break;
            }
        }
        Ok(best.map(|(_, m)| m))
    }
}

#[cfg(windows)]
fn resolve_with_directwrite(
    raw: &str,
) -> windows::core::Result<Option<directwrite_resolve::DirectWriteMatch>> {
    directwrite_resolve::resolve(raw)
}

fn escape_log_field(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn format_diagnostic_log(r: &SystemFontResolution) -> String {
    let timestamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z");
    format!(
        "[SystemFont] time=\"{}\" enabled={} config_follow_system_font={} config_json_value=\"{}\" raw_logfont_face=\"{}\" matched_en_us=\"{}\" matched_localized=\"{}\" resolved_family=\"{}\" fallback_used={} reason=\"{}\" font_source=\"{}\"",
        timestamp,
        r.enabled,
        r.config_follow_system_font,
        escape_log_field(&r.config_file_value),
        escape_log_field(&r.raw_logfont_face),
        escape_log_field(&r.matched_en_us),
        escape_log_field(&r.matched_localized),
        escape_log_field(&r.resolved_family),
        r.fallback_used,
        r.reason,
        r.font_source
    )
}

fn emit_diagnostic_log(r: &SystemFontResolution, base_dir: &Path) {
    let line = format_diagnostic_log(r);
    println!("{line}");
    // Windows GUI 子系统会吞掉 stdout：覆盖写入 md3_config.json 同级目录的 system_font.log（单行带时间戳）
    let path = base_dir.join("system_font.log");
    let _ = std::fs::write(path, format!("{line}\n"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_resolution_format_contains_required_fields() {
        let r = SystemFontResolution {
            enabled: false,
            config_follow_system_font: false,
            config_file_value: "FollowSystemFont=false".to_string(),
            ..SystemFontResolution::default()
        };
        let line = format_diagnostic_log(&r);
        assert!(line.starts_with("[SystemFont] time=\""));
        assert!(line.contains("enabled=false"));
        assert!(line.contains("config_follow_system_font=false"));
        assert!(line.contains("config_json_value=\"FollowSystemFont=false\""));
        assert!(line.contains("raw_logfont_face=\"\""));
        assert!(line.contains("matched_en_us=\"\""));
        assert!(line.contains("matched_localized=\"\""));
        assert!(line.contains("resolved_family=\"\""));
        assert!(line.contains("fallback_used=false"));
        assert!(line.contains("reason=\"disabled\""));
        assert!(line.contains("font_source=\"none\""));
    }

    #[test]
    fn diagnostic_log_escapes_quotes() {
        let r = SystemFontResolution {
            enabled: true,
            raw_logfont_face: "Foo \"Bar\"".to_string(),
            matched_en_us: "Foo".to_string(),
            matched_localized: "福".to_string(),
            resolved_family: "Foo".to_string(),
            fallback_used: false,
            reason: "ok",
            font_source: "spi",
            config_follow_system_font: true,
            config_file_value: "FollowSystemFont=true".to_string(),
        };
        assert!(format_diagnostic_log(&r).contains("raw_logfont_face=\"Foo \\\"Bar\\\"\""));
    }

    #[cfg(windows)]
    #[test]
    fn directwrite_resolves_en_us_for_common_system_font() {
        let m = resolve_with_directwrite("Microsoft YaHei UI Semibold")
            .expect("DirectWrite query should succeed");
        if let Some(m) = m {
            assert!(!m.en_us.is_empty(), "en-US family name must be extracted");
        }
    }
}

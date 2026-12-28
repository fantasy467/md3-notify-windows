//! 隔离的 Windows 系统界面字体解析模块。
//!
//! 仅在 `FollowSystemFont == true` 且运行于 Windows 时，于应用启动阶段执行一次并缓存：
//! 1) 首选 `SystemParametersInfoW(SPI_GETNONCLIENTMETRICS)` 拿到完整 `ncm.lfMessageFont`（LOGFONTW，
//!    含 faceName / lfWeight / lfCharSet 等）；仅 API 失败才回退 `HKCU\Control Panel\Desktop\WindowMetrics\MessageFont`；
//! 2) 先用 DirectWrite 官方 `IDWriteGdiInterop::CreateFontFromLOGFONT(&lfMessageFont)` 解析 GDI 全名/含字重后缀名
//!    （如 noMeiryoUI 写入的 `"鸿蒙黑体 SemiBold"`），从返回的 `IDWriteFont` 读取族名与 `GetWeight()`；
//! 3) 仅当 `CreateFontFromLOGFONT` 失败时才遍历系统字体集合：先比对 `DWRITE_INFORMATIONAL_STRING_FULL_NAME`
//!    与 `WIN32_FAMILY_NAMES + WIN32_SUBFAMILY_NAMES`（info_string），再退回去样式后缀家族名扫描（family_scan）；
//! 4) 命中后同时提取 typographic Family Name 的 en-US 英文名与本地化名，优先注入 en-US 英文名给 Slint；
//! 5) 在 `md3_config.json` 同级目录覆盖写入带时间戳的完整诊断日志 `system_font.log`（同时 stdout 一行）；
//! 6) 解析失败/为空/未匹配时静默回退应用默认字体与默认字重，不阻塞启动。
//!
//! 本模块的结果只在启动时计算一次，渲染帧/组件不会重复查询或读取注册表。

use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFontResolution {
    pub enabled: bool,
    pub raw_logfont_face: String,
    pub raw_lf_weight: u32,
    pub matched_en_us: String,
    pub matched_localized: String,
    pub resolved_family: String,
    pub resolved_weight: u32,
    pub resolve_method: &'static str,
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
            raw_lf_weight: 0,
            matched_en_us: String::new(),
            matched_localized: String::new(),
            resolved_family: String::new(),
            resolved_weight: 0,
            resolve_method: "none",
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

/// 把非整百字重（如 603）量化到最近的标准百位阶梯，供 `Theme.font-weight-floor` 注入。
///
/// Slint 1.19.1 的 femtovg/shared-parley 文本路径会把 `font-weight` 原样传给
/// `parley::style::FontWeight::new(weight as f32)`，再由 fontique 按 CSS 规则匹配字体：
/// 对静态字重家族（只有 600 / 700 两个 face）请求 603 会因“>=603 的最小字重”静默跳到 700，
/// 而请求 600 才能精确命中 SemiBold；为避免非整百值静默跳档，统一四舍五入到百位阶梯
/// （550..=649 -> 600，650..=749 -> 700，依此类推），原始值仍保留在 `raw_lf_weight` /
/// `resolved_weight` 日志字段中。
fn quantize_weight_to_standard_hundred(weight: u32) -> i32 {
    let clamped = weight.clamp(100, 900);
    (((clamped + 50) / 100) * 100).clamp(100, 900) as i32
}

/// 供 `Theme.font-weight-floor` 注入的字重下限：仅当系统字体成功解析且字重大于 400 时抬升到该值，
/// 否则返回 400（保持项目原有字重 token 不变）；非整百值在注入前量化到标准百位阶梯。
pub fn font_weight_floor() -> i32 {
    RESOLUTION
        .get()
        .map(|r| {
            if r.enabled && !r.fallback_used && r.reason == "ok" && r.resolved_weight > 400 {
                quantize_weight_to_standard_hundred(r.resolved_weight)
            } else {
                400
            }
        })
        .unwrap_or(400)
}

/// 当前 Slint 渲染后端观测名：优先环境变量 `SLINT_BACKEND`（与 BackendSelector 实际选择一致），
/// 否则按编译 features 与默认发行配置（renderer-skia）推断。
pub fn active_renderer_name_for_log() -> String {
    active_renderer_name()
}

fn active_renderer_name() -> String {
    if let Ok(raw) = std::env::var("SLINT_BACKEND") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_ascii_lowercase();
        }
    }
    if cfg!(feature = "renderer-skia") {
        "winit-skia".to_string()
    } else if cfg!(feature = "renderer-femtovg") {
        "winit-femtovg".to_string()
    } else if cfg!(feature = "renderer-software") {
        "winit-software".to_string()
    } else {
        "slint_default".to_string()
    }
}

/// Slint 1.19.1 未暴露应用侧文本抗锯齿模式设置，当前项目完全沿用 Slint 默认文本栅格化。
fn text_antialias_mode_name() -> &'static str {
    "slint_default"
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

#[allow(clippy::too_many_arguments)]
fn fallback(
    enabled: bool,
    raw: &str,
    raw_lf_weight: u32,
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
        raw_lf_weight,
        matched_en_us: matched_en_us.to_string(),
        matched_localized: matched_localized.to_string(),
        resolved_family: String::new(),
        resolved_weight: 0,
        resolve_method: "none",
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
            0,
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
            0,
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
    use windows::Win32::Graphics::Gdi::LOGFONTW;

    let (lf, raw, font_source): (LOGFONTW, String, &'static str) = match read_spi_logfont() {
        Ok(lf) => {
            let face = decode_utf16_until_nul(&lf.lfFaceName);
            if face.trim().is_empty() {
                // API 调用成功但面名为空：不读注册表，直接静默回退默认字体
                return fallback(
                    enabled,
                    "",
                    lf.lfWeight.max(0) as u32,
                    "",
                    "",
                    true,
                    "api_failed",
                    "spi",
                    config_file_value,
                );
            }
            (lf, face, "spi")
        }
        Err(()) => match read_registry_logfont() {
            Some(lf) => {
                let face = decode_utf16_until_nul(&lf.lfFaceName);
                if face.trim().is_empty() {
                    return fallback(
                        enabled,
                        "",
                        lf.lfWeight.max(0) as u32,
                        "",
                        "",
                        true,
                        "api_failed",
                        "registry",
                        config_file_value,
                    );
                }
                (lf, face, "registry")
            }
            None => {
                return fallback(
                    enabled,
                    "",
                    0,
                    "",
                    "",
                    true,
                    "api_failed",
                    "registry",
                    config_file_value,
                );
            }
        },
    };
    let raw_lf_weight = lf.lfWeight.max(0) as u32;

    match resolve_with_directwrite(&lf, &raw) {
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
                    raw_lf_weight,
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
                raw_lf_weight,
                matched_en_us: m.en_us,
                matched_localized: m.localized,
                resolved_family: resolved,
                resolved_weight: m.weight,
                resolve_method: m.method,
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
            raw_lf_weight,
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
            raw_lf_weight,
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

/// 首选 API：SystemParametersInfoW(SPI_GETNONCLIENTMETRICS)，保留完整 `lfMessageFont`（LOGFONTW）。
#[cfg(windows)]
fn read_spi_logfont() -> Result<windows::Win32::Graphics::Gdi::LOGFONTW, ()> {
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
        Ok(ncm.lfMessageFont)
    }
}

/// 仅在 SPI 失败时退化读取注册表 `MessageFont`（REG_BINARY 的完整 LOGFONTW）。
#[cfg(windows)]
fn read_registry_logfont() -> Option<windows::Win32::Graphics::Gdi::LOGFONTW> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::Graphics::Gdi::LOGFONTW;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::core::w;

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
    if res != ERROR_SUCCESS || size < 28 {
        return None;
    }
    let mut lf: LOGFONTW = unsafe { std::mem::zeroed() };
    let copy_len = (size as usize)
        .min(std::mem::size_of::<LOGFONTW>())
        .min(buf.len());
    unsafe {
        std::ptr::copy_nonoverlapping(buf.as_ptr(), &mut lf as *mut LOGFONTW as *mut u8, copy_len);
    }
    Some(lf)
}

#[cfg(windows)]
mod directwrite_resolve {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
        DWRITE_INFORMATIONAL_STRING_FULL_NAME, DWRITE_INFORMATIONAL_STRING_ID,
        DWRITE_INFORMATIONAL_STRING_WIN32_FAMILY_NAMES,
        DWRITE_INFORMATIONAL_STRING_WIN32_SUBFAMILY_NAMES, IDWriteFactory, IDWriteFont,
        IDWriteFontCollection, IDWriteFontFamily, IDWriteLocalizedStrings,
    };
    use windows::Win32::Graphics::Gdi::LOGFONTW;
    use windows::core::BOOL;

    #[derive(Debug, Clone, Default)]
    pub struct DirectWriteMatch {
        pub en_us: String,
        pub localized: String,
        pub weight: u32,
        pub method: &'static str,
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

    fn read_localized_entries(list: &IDWriteLocalizedStrings) -> Vec<(String, String)> {
        let count = unsafe { list.GetCount() };
        let mut entries = Vec::with_capacity(count as usize);
        for i in 0..count {
            if let Some(name) = localized_string(list, i) {
                entries.push((localized_locale(list, i), name));
            }
        }
        entries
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
            "半粗",
            "特粗",
            "粗体",
            "中等",
            "常规",
            "细体",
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
                // 中文样式后缀常见无空格连写（如「鸿蒙黑体半粗」）
                let s_lower = suffix.to_lowercase();
                if suffix.chars().any(|c| !c.is_ascii())
                    && lower.ends_with(&s_lower)
                    && current.len() > suffix.len()
                {
                    let cut = current.len() - suffix.len();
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

    fn compare_info_name(raw: &str, candidate: &str) -> u32 {
        let raw_trim = raw.trim().trim_start_matches('@').trim();
        let cand_trim = candidate.trim().trim_start_matches('@').trim();
        if raw_trim.is_empty() || cand_trim.is_empty() {
            return 0;
        }
        if raw_trim.to_lowercase() == cand_trim.to_lowercase() {
            100
        } else if normalize_loose(raw_trim) == normalize_loose(cand_trim) {
            90
        } else {
            0
        }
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

    fn extract_names(entries: &[(String, String)], system_locale: &str) -> (String, String) {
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
        (en_us, localized)
    }

    fn extract_family_entries(font: &IDWriteFont) -> Option<Vec<(String, String)>> {
        let family = unsafe { font.GetFontFamily().ok()? };
        let names = unsafe { family.GetFamilyNames().ok()? };
        let entries = read_localized_entries(&names);
        if entries.is_empty() {
            None
        } else {
            Some(entries)
        }
    }

    fn build_match(
        font: &IDWriteFont,
        system_locale: &str,
        method: &'static str,
    ) -> Option<DirectWriteMatch> {
        let entries = extract_family_entries(font)?;
        let (en_us, localized) = extract_names(&entries, system_locale);
        if en_us.trim().is_empty() && localized.trim().is_empty() {
            return None;
        }
        let weight = unsafe { font.GetWeight().0 }.max(0) as u32;
        Some(DirectWriteMatch {
            en_us,
            localized,
            weight,
            method,
        })
    }

    fn get_info_strings(font: &IDWriteFont, id: DWRITE_INFORMATIONAL_STRING_ID) -> Vec<String> {
        let mut strings: Option<IDWriteLocalizedStrings> = None;
        let mut exists = BOOL(0);
        let ok = unsafe { font.GetInformationalStrings(id, &mut strings, &mut exists) }.is_ok();
        if !ok || !exists.as_bool() {
            return Vec::new();
        }
        let Some(list) = strings else {
            return Vec::new();
        };
        read_localized_entries(&list)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    /// 兜底 1：遍历系统字体集合，比对 FULL_NAME 与 WIN32_FAMILY_NAMES + WIN32_SUBFAMILY_NAMES。
    fn scan_info_strings(
        collection: &IDWriteFontCollection,
        raw: &str,
        system_locale: &str,
    ) -> Option<DirectWriteMatch> {
        let family_count = unsafe { collection.GetFontFamilyCount() };
        let mut best: Option<(u32, IDWriteFont)> = None;
        'outer: for idx in 0..family_count {
            let Ok(family) = (unsafe { collection.GetFontFamily(idx) }) else {
                continue;
            };
            let font_count = unsafe { family.GetFontCount() };
            for fi in 0..font_count {
                let Ok(font) = (unsafe { family.GetFont(fi) }) else {
                    continue;
                };
                let full_names = get_info_strings(&font, DWRITE_INFORMATIONAL_STRING_FULL_NAME);
                let win_families =
                    get_info_strings(&font, DWRITE_INFORMATIONAL_STRING_WIN32_FAMILY_NAMES);
                let win_subfamilies =
                    get_info_strings(&font, DWRITE_INFORMATIONAL_STRING_WIN32_SUBFAMILY_NAMES);
                let mut score = 0u32;
                for name in &full_names {
                    score = score.max(compare_info_name(raw, name));
                }
                for fam in &win_families {
                    for sub in &win_subfamilies {
                        let combined = format!("{fam} {sub}");
                        score = score.max(compare_info_name(raw, &combined));
                    }
                }
                if score == 0 {
                    continue;
                }
                let improve = best.as_ref().map(|(s, _)| score > *s).unwrap_or(true);
                if improve {
                    best = Some((score, font));
                }
                if score >= 100 {
                    break 'outer;
                }
            }
        }
        let (_, font) = best?;
        build_match(&font, system_locale, "info_string")
    }

    fn parse_weight_from_face(raw: &str) -> u32 {
        let lower = raw.to_lowercase();
        if lower.contains("extrabold")
            || lower.contains("extra bold")
            || lower.contains("ultrabold")
            || lower.contains("ultra bold")
            || lower.contains("特粗")
        {
            800
        } else if lower.contains("semibold")
            || lower.contains("semi bold")
            || lower.contains("demibold")
            || lower.contains("demi bold")
            || lower.contains("半粗")
        {
            600
        } else if lower.contains("bold") || lower.contains("粗体") {
            700
        } else if lower.contains("medium") || lower.contains("中等") {
            500
        } else if lower.contains("extralight")
            || lower.contains("extra light")
            || lower.contains("ultralight")
            || lower.contains("ultra light")
        {
            200
        } else if lower.contains("light") || lower.contains("细体") {
            300
        } else if lower.contains("thin") {
            100
        } else if lower.contains("black") || lower.contains("heavy") {
            900
        } else {
            400
        }
    }

    fn pick_font_for_weight(
        family: &IDWriteFontFamily,
        desired_weight: u32,
    ) -> Option<IDWriteFont> {
        let desired = desired_weight.clamp(100, 900);
        let count = unsafe { family.GetFontCount() };
        let mut best: Option<(u32, IDWriteFont)> = None;
        for i in 0..count {
            let Ok(font) = (unsafe { family.GetFont(i) }) else {
                continue;
            };
            let weight = unsafe { font.GetWeight().0 }.max(0) as u32;
            let dist = weight.abs_diff(desired);
            let improve = best.as_ref().map(|(d, _)| dist < *d).unwrap_or(true);
            if improve {
                best = Some((dist, font));
            }
        }
        if let Some((_, font)) = best {
            return Some(font);
        }
        unsafe {
            family
                .GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT(desired as i32),
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
                .ok()
        }
    }

    /// 兜底 2：去掉末尾样式后缀后按 Family Name 扫描（同时记录匹配 IDWriteFont 的实际字重）。
    fn scan_family_names(
        collection: &IDWriteFontCollection,
        raw: &str,
        raw_lf_weight: i32,
        system_locale: &str,
    ) -> Option<DirectWriteMatch> {
        let count = unsafe { collection.GetFontFamilyCount() };
        let desired_weight = if raw_lf_weight > 0 {
            raw_lf_weight.clamp(100, 900) as u32
        } else {
            parse_weight_from_face(raw)
        };
        let mut best: Option<(u32, IDWriteFont)> = None;
        for idx in 0..count {
            let Ok(family) = (unsafe { collection.GetFontFamily(idx) }) else {
                continue;
            };
            let Ok(names) = (unsafe { family.GetFamilyNames() }) else {
                continue;
            };
            let entries = read_localized_entries(&names);
            if entries.is_empty() {
                continue;
            }
            let score = score_match(raw, &entries);
            if score == 0 {
                continue;
            }
            let improve = best.as_ref().map(|(s, _)| score > *s).unwrap_or(true);
            if improve {
                if let Some(font) = pick_font_for_weight(&family, desired_weight) {
                    best = Some((score, font));
                }
            }
            if score >= 100 {
                break;
            }
        }
        let (_, font) = best?;
        build_match(&font, system_locale, "family_scan")
    }

    /// DirectWrite 解析：GDI Interop 官方 LOGFONTW 匹配优先，失败后 info_string → family_scan 兜底。
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn strips_gdi_weight_suffix_for_chinese_full_name() {
            assert_eq!(strip_gdi_style_suffix("鸿蒙黑体 SemiBold"), "鸿蒙黑体");
            assert_eq!(strip_gdi_style_suffix("鸿蒙黑体 Semi Bold"), "鸿蒙黑体");
            assert_eq!(strip_gdi_style_suffix("鸿蒙黑体半粗"), "鸿蒙黑体");
            assert_eq!(parse_weight_from_face("鸿蒙黑体 SemiBold"), 600);
            assert_eq!(parse_weight_from_face("鸿蒙黑体 Bold"), 700);
        }

        #[test]
        fn info_name_compare_tolerates_spacing_and_case() {
            assert_eq!(
                compare_info_name("鸿蒙黑体 SemiBold", "鸿蒙黑体SemiBold"),
                90
            );
            assert_eq!(
                compare_info_name("鸿蒙黑体 SemiBold", "鸿蒙黑体 SemiBold"),
                100
            );
            assert_eq!(
                compare_info_name("鸿蒙黑体 SemiBold", "HarmonyOS Sans SC"),
                0
            );
        }
    }

    pub fn resolve(
        factory: &IDWriteFactory,
        logfont: &LOGFONTW,
        raw: &str,
    ) -> windows::core::Result<Option<DirectWriteMatch>> {
        let system_locale = current_system_locale();

        // 1) 官方 API：完整 LOGFONTW → IDWriteFont（正确解析 GDI 全名/含字重后缀名如 "鸿蒙黑体 SemiBold"）
        if let Ok(interop) = unsafe { factory.GetGdiInterop() } {
            if let Ok(font) = unsafe { interop.CreateFontFromLOGFONT(logfont as *const LOGFONTW) } {
                if let Some(m) = build_match(&font, &system_locale, "gdi_interop") {
                    return Ok(Some(m));
                }
            }
        }

        // 2) 兜底：遍历系统字体集合
        let mut collection_opt: Option<IDWriteFontCollection> = None;
        unsafe {
            factory.GetSystemFontCollection(&mut collection_opt, false)?;
        }
        let Some(collection) = collection_opt else {
            return Ok(None);
        };
        if let Some(m) = scan_info_strings(&collection, raw, &system_locale) {
            return Ok(Some(m));
        }
        if let Some(m) = scan_family_names(&collection, raw, logfont.lfWeight, &system_locale) {
            return Ok(Some(m));
        }
        Ok(None)
    }
}

#[cfg(windows)]
fn resolve_with_directwrite(
    logfont: &windows::Win32::Graphics::Gdi::LOGFONTW,
    raw: &str,
) -> windows::core::Result<Option<directwrite_resolve::DirectWriteMatch>> {
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
    };
    let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    directwrite_resolve::resolve(&factory, logfont, raw)
}

fn escape_log_field(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn format_diagnostic_log(r: &SystemFontResolution) -> String {
    let timestamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z");
    format!(
        "[SystemFont] time=\"{}\" enabled={} config_follow_system_font={} config_json_value=\"{}\" raw_logfont_face=\"{}\" raw_lf_weight={} matched_en_us=\"{}\" matched_localized=\"{}\" resolved_family=\"{}\" resolved_weight={} resolve_method=\"{}\" fallback_used={} reason=\"{}\" font_source=\"{}\" renderer=\"{}\" text_antialias_mode=\"{}\"",
        timestamp,
        r.enabled,
        r.config_follow_system_font,
        escape_log_field(&r.config_file_value),
        escape_log_field(&r.raw_logfont_face),
        r.raw_lf_weight,
        escape_log_field(&r.matched_en_us),
        escape_log_field(&r.matched_localized),
        escape_log_field(&r.resolved_family),
        r.resolved_weight,
        r.resolve_method,
        r.fallback_used,
        r.reason,
        r.font_source,
        escape_log_field(&active_renderer_name()),
        text_antialias_mode_name()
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
        assert!(line.contains("raw_lf_weight=0"));
        assert!(line.contains("matched_en_us=\"\""));
        assert!(line.contains("matched_localized=\"\""));
        assert!(line.contains("resolved_family=\"\""));
        assert!(line.contains("resolved_weight=0"));
        assert!(line.contains("resolve_method=\"none\""));
        assert!(line.contains("fallback_used=false"));
        assert!(line.contains("reason=\"disabled\""));
        assert!(line.contains("font_source=\"none\""));
        assert!(line.contains("renderer=\""));
        assert!(line.contains("text_antialias_mode=\"slint_default\""));
    }

    #[test]
    fn diagnostic_log_escapes_quotes() {
        let r = SystemFontResolution {
            enabled: true,
            raw_logfont_face: "Foo \"Bar\"".to_string(),
            raw_lf_weight: 600,
            matched_en_us: "Foo".to_string(),
            matched_localized: "福".to_string(),
            resolved_family: "Foo".to_string(),
            resolved_weight: 600,
            resolve_method: "gdi_interop",
            fallback_used: false,
            reason: "ok",
            font_source: "spi",
            config_follow_system_font: true,
            config_file_value: "FollowSystemFont=true".to_string(),
        };
        let line = format_diagnostic_log(&r);
        assert!(line.contains("raw_logfont_face=\"Foo \\\"Bar\\\"\""));
        assert!(line.contains("raw_lf_weight=600"));
        assert!(line.contains("resolved_weight=600"));
        assert!(line.contains("resolve_method=\"gdi_interop\""));
        assert!(line.contains("renderer=\""));
        assert!(line.contains("text_antialias_mode=\"slint_default\""));
    }

    #[cfg(windows)]
    #[test]
    fn directwrite_gdi_interop_resolves_common_system_font_weight() {
        let mut lf: windows::Win32::Graphics::Gdi::LOGFONTW = unsafe { std::mem::zeroed() };
        let face: Vec<u16> = "Microsoft YaHei UI Semibold".encode_utf16().collect();
        lf.lfFaceName[..face.len()].copy_from_slice(&face);
        lf.lfWeight = 600;
        let m = resolve_with_directwrite(&lf, "Microsoft YaHei UI Semibold")
            .expect("DirectWrite query should succeed");
        if let Some(m) = m {
            assert!(!m.en_us.is_empty(), "en-US family name must be extracted");
            assert_eq!(m.weight, 600);
            assert_eq!(m.method, "gdi_interop");
        }
    }
    #[test]
    fn weight_floor_quantizes_non_hundred_values_to_standard_steps() {
        assert_eq!(quantize_weight_to_standard_hundred(603), 600);
        assert_eq!(quantize_weight_to_standard_hundred(550), 600);
        assert_eq!(quantize_weight_to_standard_hundred(649), 600);
        assert_eq!(quantize_weight_to_standard_hundred(650), 700);
        assert_eq!(quantize_weight_to_standard_hundred(549), 500);
        assert_eq!(quantize_weight_to_standard_hundred(400), 400);
        assert_eq!(quantize_weight_to_standard_hundred(950), 900);
        assert_eq!(quantize_weight_to_standard_hundred(50), 100);
    }

}

//! 隔离的 Windows 系统界面字体解析模块。
//!
//! 仅在 `FollowSystemFont == true` 且运行于 Windows 时，于应用启动阶段执行一次并缓存：
//! 1) `SystemParametersInfoW(SPI_GETNONCLIENTMETRICS).lfMessageFont.lfFaceName`（失败才回退
//!    `HKCU\Control Panel\Desktop\WindowMetrics\MessageFont` REG_BINARY LOGFONTW 偏移 28 起的 UTF-16LE）；
//! 2) 用 DirectWrite `IDWriteFactory::GetSystemFontCollection` 遍历系统字体并比对**所有本地化名称表**
//!    （含 zh-CN / zh-TW / en-US / 当前系统 locale，并兼容 noMeiryoUI 写入的 GDI 面名样式后缀）；
//! 3) 输出一行结构化 `[SystemFont]` 启动诊断日志；解析失败静默回退应用默认字体（空字符串）。
//!
//! 本模块的结果只在启动时计算一次，渲染帧/组件不会重复查询或读取注册表。

use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFontResolution {
    pub enabled: bool,
    pub raw_logfont_face: String,
    pub resolved_family: String,
    pub fallback_used: bool,
    pub reason: &'static str,
}

impl Default for SystemFontResolution {
    fn default() -> Self {
        Self {
            enabled: false,
            raw_logfont_face: String::new(),
            resolved_family: String::new(),
            fallback_used: false,
            reason: "disabled",
        }
    }
}

static RESOLUTION: OnceLock<SystemFontResolution> = OnceLock::new();

/// 应用启动阶段调用一次；后续调用直接返回缓存结果，不重复读取系统字体或追加诊断日志。
pub fn initialize(enabled: bool) -> &'static SystemFontResolution {
    RESOLUTION.get_or_init(|| {
        let resolution = resolve(enabled);
        emit_diagnostic_log(&resolution);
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

fn fallback(enabled: bool, raw: &str, fallback_used: bool, reason: &'static str) -> SystemFontResolution {
    SystemFontResolution {
        enabled,
        raw_logfont_face: raw.to_string(),
        resolved_family: String::new(),
        fallback_used,
        reason,
    }
}

fn resolve(enabled: bool) -> SystemFontResolution {
    if !enabled {
        return SystemFontResolution {
            enabled: false,
            raw_logfont_face: String::new(),
            resolved_family: String::new(),
            fallback_used: false,
            reason: "disabled",
        };
    }
    #[cfg(not(windows))]
    {
        fallback(true, "", true, "non_windows")
    }
    #[cfg(windows)]
    {
        resolve_windows(enabled)
    }
}

#[cfg(windows)]
fn resolve_windows(enabled: bool) -> SystemFontResolution {
    let raw = match read_spi_message_face() {
        Ok(face) => {
            let trimmed = face.trim().trim_matches('\0').trim();
            if trimmed.is_empty() {
                // API 调用成功但面名为空：不读注册表，直接静默回退默认字体
                return fallback(enabled, "", true, "api_failed");
            }
            trimmed.to_string()
        }
        Err(()) => match read_registry_message_face() {
            Some(face) if !face.trim().is_empty() => face.trim().to_string(),
            _ => return fallback(enabled, "", true, "api_failed"),
        },
    };

    match resolve_with_directwrite(&raw) {
        Ok(Some(resolved)) if !resolved.trim().is_empty() => SystemFontResolution {
            enabled: true,
            raw_logfont_face: raw,
            resolved_family: resolved,
            fallback_used: false,
            reason: "ok",
        },
        Ok(_) => fallback(enabled, &raw, true, "not_found"),
        Err(_) => fallback(enabled, &raw, true, "api_failed"),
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
        SystemParametersInfoW, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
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
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};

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
    let face = String::from_utf16_lossy(&units).trim().trim_matches('\0').trim().to_string();
    if face.is_empty() { None } else { Some(face) }
}

#[cfg(windows)]
mod directwrite_resolve {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    use windows::Win32::Graphics::DirectWrite::{
        DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteLocalizedStrings,
        DWRITE_FACTORY_TYPE_SHARED,
    };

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
            "ExtraBold", "SemiBold", "Semibold", "DemiBold", "UltraBold", "ExtraLight",
            "SemiLight", "UltraLight", "Semilight", "Semi Light", "Extra Bold", "Semi Bold",
            "Regular", "Normal", "Medium", "Bold", "Heavy", "Black", "Light", "Thin",
            "Italic", "Oblique",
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
            } else if !name_lower.is_empty() && raw_lower.starts_with(&name_lower) {
                // 例如 GDI 面名 = DirectWrite 族名 + 未列出的样式后缀 / 本地化后缀
                if raw_lower.as_bytes().get(name_lower.len()) == Some(&b' ') {
                    score = 75;
                }
            }
            if score > best {
                best = score;
            }
        }
        best
    }

    fn choose_canonical(entries: &[(String, String)], system_locale: &str) -> Option<String> {
        let sys_lower = system_locale.to_lowercase();
        let find_locale = |want: &str| -> Option<String> {
            entries
                .iter()
                .find(|(locale, _)| locale.eq_ignore_ascii_case(want))
                .map(|(_, name)| name.clone())
        };
        find_locale("en-US")
            .or_else(|| {
                entries
                    .iter()
                    .find(|(locale, _)| locale.to_lowercase() == sys_lower)
                    .map(|(_, name)| name.clone())
            })
            .or_else(|| find_locale("zh-CN"))
            .or_else(|| find_locale("zh-TW"))
            .or_else(|| entries.first().map(|(_, name)| name.clone()))
    }

    /// DirectWrite 校验并解析出标准 Family Name（对所有本地化名称表进行比对）。
    pub fn resolve(raw: &str) -> windows::core::Result<Option<String>> {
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
        let mut best: Option<(u32, String)> = None;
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
                if let Some(canonical) = choose_canonical(&entries, &system_locale) {
                    best = Some((score, canonical));
                }
            }
            if score >= 100 {
                break;
            }
        }
        Ok(best.map(|(_, name)| name))
    }
}

#[cfg(windows)]
fn resolve_with_directwrite(raw: &str) -> windows::core::Result<Option<String>> {
    directwrite_resolve::resolve(raw)
}

fn escape_log_field(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn format_diagnostic_log(r: &SystemFontResolution) -> String {
    format!(
        "[SystemFont] enabled={} raw_logfont_face=\"{}\" resolved_family=\"{}\" fallback_used={} reason=\"{}\"",
        r.enabled,
        escape_log_field(&r.raw_logfont_face),
        escape_log_field(&r.resolved_family),
        r.fallback_used,
        r.reason
    )
}

fn emit_diagnostic_log(r: &SystemFontResolution) {
    let line = format_diagnostic_log(r);
    println!("{line}");
    // Release 构建为 windows 子系统，标准输出在资源管理器中不可见；同步覆盖写入单行日志便于实机验证。
    let temp = std::env::var_os("TEMP").or_else(|| std::env::var_os("TMP"));
    if let Some(dir) = temp {
        let path = std::path::PathBuf::from(dir).join("md3-notify-rust-system-font.log");
        let _ = std::fs::write(path, format!("{line}\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_resolution_format_is_exact_single_line() {
        let r = SystemFontResolution {
            enabled: false,
            raw_logfont_face: String::new(),
            resolved_family: String::new(),
            fallback_used: false,
            reason: "disabled",
        };
        assert_eq!(
            format_diagnostic_log(&r),
            "[SystemFont] enabled=false raw_logfont_face=\"\" resolved_family=\"\" fallback_used=false reason=\"disabled\""
        );
    }

    #[test]
    fn diagnostic_log_escapes_quotes() {
        let r = SystemFontResolution {
            enabled: true,
            raw_logfont_face: "Foo \"Bar\"".to_string(),
            resolved_family: "Foo".to_string(),
            fallback_used: false,
            reason: "ok",
        };
        assert!(format_diagnostic_log(&r).contains("raw_logfont_face=\"Foo \\\"Bar\\\"\""));
    }

    #[cfg(windows)]
    #[test]
    fn directwrite_resolves_common_system_fonts() {
        // 仅验证 DirectWrite 收集流程与本地化匹配，不要求测试机系统消息字体为特定字体
        assert!(resolve_with_directwrite("Segoe UI").is_ok());
    }
}

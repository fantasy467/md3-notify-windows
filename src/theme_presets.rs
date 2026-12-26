//! MD3E 全局主题标准：默认「云海蓝（Cloud Blue）」+ 13 套内置主题色预设。
//!
//! - 所有预设整体比标准 MD3 浅一档（Light primary Tone 48-52、容器 Tone 92-94、页面底色 Tone 95-96）；
//! - Light 有卡片页：页面背景使用预设 Light bg，卡片/输入框/分组行一律纯白 `#FFFFFF`；
//! - Dark 有卡片页：页面背景使用预设 Dark bg，卡片使用预设 Dark card，悬浮层固定 `#2B2930`
//!   （极简黑白预设使用 `#2A2A2D`）；
//! - `secondary-container` 复用 `primary-container`，`on-secondary-container` 复用 `on-primary-container`，
//!   tertiary 系列同样复用 primary 系列以保持色系纯粹；
//! - 中性文字与错误色采用全局基准（极简黑白预设无色相偏移）。

pub const DEFAULT_PRESET_ID: &str = "cloud_blue";
pub const DEFAULT_THEME_MODE: &str = "system";

const THEME_MODES: [&str; 3] = ["system", "light", "dark"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePalette {
    pub primary: [u8; 3],
    pub on_primary: [u8; 3],
    pub primary_container: [u8; 3],
    pub on_primary_container: [u8; 3],
    pub secondary: [u8; 3],
    pub on_secondary: [u8; 3],
    pub secondary_container: [u8; 3],
    pub on_secondary_container: [u8; 3],
    pub tertiary: [u8; 3],
    pub on_tertiary: [u8; 3],
    pub tertiary_container: [u8; 3],
    pub on_tertiary_container: [u8; 3],
    pub error: [u8; 3],
    pub on_error: [u8; 3],
    pub error_container: [u8; 3],
    pub on_error_container: [u8; 3],
    pub surface: [u8; 3],
    pub surface_container_lowest: [u8; 3],
    pub surface_container_low: [u8; 3],
    pub surface_container: [u8; 3],
    pub surface_container_high: [u8; 3],
    pub surface_container_highest: [u8; 3],
    pub page_bg: [u8; 3],
    pub card_bg: [u8; 3],
    pub floating_bg: [u8; 3],
    pub toolbar_bg: [u8; 3],
    pub field_bg: [u8; 3],
    pub on_surface: [u8; 3],
    pub on_surface_variant: [u8; 3],
    pub outline: [u8; 3],
    pub outline_variant: [u8; 3],
}

#[derive(Debug, Clone, Copy)]
struct PresetMode {
    primary: &'static str,
    on_primary: &'static str,
    primary_container: &'static str,
    on_primary_container: &'static str,
    bg: &'static str,
    card: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePreset {
    pub id: &'static str,
    /// 中文显示名（UI 侧通过 Theme.theme-preset-names 使用；保留在预设表中便于测试/维护查阅）
    #[allow(dead_code)]
    pub name_zh: &'static str,
    light: PresetMode,
    dark: PresetMode,
}

const fn m(
    primary: &'static str,
    on_primary: &'static str,
    primary_container: &'static str,
    on_primary_container: &'static str,
    bg: &'static str,
    card: &'static str,
) -> PresetMode {
    PresetMode {
        primary,
        on_primary,
        primary_container,
        on_primary_container,
        bg,
        card,
    }
}

const PRESETS: [ThemePreset; 13] = [
    ThemePreset {
        id: "cloud_blue",
        name_zh: "云海蓝",
        light: m(
            "#5B72A4", "#FFFFFF", "#E3EBFA", "#2A3D66", "#F1F4F9", "#FFFFFF",
        ),
        dark: m(
            "#BACDF7", "#1F325A", "#3B4E76", "#E3EBFA", "#12151C", "#1E222B",
        ),
    },
    ThemePreset {
        id: "soft_lavender",
        name_zh: "雾薰紫",
        light: m(
            "#7A6AA8", "#FFFFFF", "#ECE7FA", "#3A2C63", "#F3F1F8", "#FFFFFF",
        ),
        dark: m(
            "#CBC0F0", "#2F2256", "#4B3E72", "#ECE7FA", "#14121A", "#211F28",
        ),
    },
    ThemePreset {
        id: "dusty_rose",
        name_zh: "莓果粉",
        light: m(
            "#B06A82", "#FFFFFF", "#FBE7EE", "#5D243A", "#F8F2F4", "#FFFFFF",
        ),
        dark: m(
            "#F2B8CB", "#4E1D30", "#6E364B", "#FBE7EE", "#181214", "#261E21",
        ),
    },
    ThemePreset {
        id: "peach_coral",
        name_zh: "珊瑚桃",
        light: m(
            "#B8735B", "#FFFFFF", "#FBEAE3", "#5E2C1B", "#F8F2F0", "#FFFFFF",
        ),
        dark: m(
            "#F2BEAB", "#4F2314", "#713D2B", "#FBEAE3", "#181311", "#26201D",
        ),
    },
    ThemePreset {
        id: "soft_amber",
        name_zh: "琥珀杏",
        light: m(
            "#A68443", "#FFFFFF", "#F8F0DC", "#4E3911", "#F7F4EE", "#FFFFFF",
        ),
        dark: m(
            "#E5C98E", "#422F0A", "#624C21", "#F8F0DC", "#171510", "#25221B",
        ),
    },
    ThemePreset {
        id: "sage_green",
        name_zh: "鼠尾草绿",
        light: m(
            "#5D8768", "#FFFFFF", "#E3F2E7", "#22442B", "#F1F6F2", "#FFFFFF",
        ),
        dark: m(
            "#B5D7BD", "#183720", "#34553C", "#E3F2E7", "#111613", "#1D2420",
        ),
    },
    ThemePreset {
        id: "mint_teal",
        name_zh: "薄荷青",
        light: m(
            "#4B8A85", "#FFFFFF", "#DFF2F0", "#174440", "#F0F6F5", "#FFFFFF",
        ),
        dark: m(
            "#A8DAD5", "#0F3734", "#2B5652", "#DFF2F0", "#101616", "#1C2423",
        ),
    },
    ThemePreset {
        id: "mist_cyan",
        name_zh: "雾天蓝",
        light: m(
            "#4B819E", "#FFFFFF", "#E0F0F8", "#173F54", "#F0F5F8", "#FFFFFF",
        ),
        dark: m(
            "#AAD3E8", "#0F3347", "#2B5065", "#E0F0F8", "#101518", "#1C2327",
        ),
    },
    ThemePreset {
        id: "periwinkle_indigo",
        name_zh: "靛青蓝",
        light: m(
            "#636DB0", "#FFFFFF", "#E6E9FA", "#283068", "#F2F3F9", "#FFFFFF",
        ),
        dark: m(
            "#BFC6F7", "#1D255C", "#3B437A", "#E6E9FA", "#12131A", "#1F2029",
        ),
    },
    ThemePreset {
        id: "soft_lilac",
        name_zh: "丁香粉紫",
        light: m(
            "#996B99", "#FFFFFF", "#F5E6F5", "#4D274D", "#F7F2F7", "#FFFFFF",
        ),
        dark: m(
            "#E3BCE3", "#411D41", "#603860", "#F5E6F5", "#171217", "#251E25",
        ),
    },
    ThemePreset {
        id: "soft_olive",
        name_zh: "抹茶橄榄",
        light: m(
            "#7A854D", "#FFFFFF", "#EEF2DC", "#3A4219", "#F4F6F0", "#FFFFFF",
        ),
        dark: m(
            "#C9D2A0", "#2E3512", "#4B532A", "#EEF2DC", "#141610", "#21241C",
        ),
    },
    ThemePreset {
        id: "warm_sand",
        name_zh: "暖沙褐",
        light: m(
            "#8F7B6B", "#FFFFFF", "#F4EDE7", "#47362A", "#F6F3F1", "#FFFFFF",
        ),
        dark: m(
            "#D6C5B8", "#3B2B20", "#5A4739", "#F4EDE7", "#161412", "#24211E",
        ),
    },
    ThemePreset {
        id: "monochrome",
        name_zh: "极简黑白",
        light: m(
            "#3F3F46", "#FFFFFF", "#E4E4E7", "#18181B", "#F4F4F5", "#FFFFFF",
        ),
        dark: m(
            "#E4E4E7", "#18181B", "#2E2E32", "#F4F4F5", "#121212", "#1E1E1E",
        ),
    },
];

pub fn normalize_theme_mode(value: &str) -> &'static str {
    let trimmed = value.trim();
    THEME_MODES
        .iter()
        .copied()
        .find(|m| m.eq_ignore_ascii_case(trimmed))
        .unwrap_or(DEFAULT_THEME_MODE)
}

pub fn theme_mode_index(value: &str) -> i32 {
    let normalized = normalize_theme_mode(value);
    THEME_MODES
        .iter()
        .position(|m| *m == normalized)
        .unwrap_or(0) as i32
}

pub fn theme_mode_at(index: i32) -> &'static str {
    if index < 0 {
        return THEME_MODES[0];
    }
    THEME_MODES
        .get(index as usize)
        .copied()
        .unwrap_or(THEME_MODES[0])
}

pub fn normalize_preset_id(value: &str) -> &'static str {
    let trimmed = value.trim();
    PRESETS
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(trimmed))
        .map(|p| p.id)
        .unwrap_or(DEFAULT_PRESET_ID)
}

pub fn preset_index(value: &str) -> i32 {
    let normalized = normalize_preset_id(value);
    PRESETS.iter().position(|p| p.id == normalized).unwrap_or(0) as i32
}

pub fn preset_id_at(index: i32) -> &'static str {
    if index < 0 {
        return PRESETS[0].id;
    }
    PRESETS
        .get(index as usize)
        .map(|p| p.id)
        .unwrap_or(PRESETS[0].id)
}

pub fn find_preset(id: &str) -> &'static ThemePreset {
    let normalized = normalize_preset_id(id);
    PRESETS
        .iter()
        .find(|p| p.id == normalized)
        .unwrap_or(&PRESETS[0])
}

fn rgb(hex: &str) -> [u8; 3] {
    let h = hex.trim().trim_start_matches('#');
    let parse = |range: std::ops::Range<usize>| -> u8 {
        u8::from_str_radix(h.get(range).unwrap_or("00"), 16).unwrap_or(0)
    };
    [parse(0..2), parse(2..4), parse(4..6)]
}

fn mix(a: [u8; 3], b: [u8; 3], b_weight: f32) -> [u8; 3] {
    let w = b_weight.clamp(0.0, 1.0);
    let blend = |x: u8, y: u8| -> u8 {
        ((x as f32) * (1.0 - w) + (y as f32) * w)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [blend(a[0], b[0]), blend(a[1], b[1]), blend(a[2], b[2])]
}

/// 解析指定预设与深浅模式下的完整颜色 Token。
pub fn resolve_palette(preset_id: &str, dark: bool) -> ThemePalette {
    let preset = find_preset(preset_id);
    let mode = if dark { preset.dark } else { preset.light };
    let primary = rgb(mode.primary);
    let on_primary = rgb(mode.on_primary);
    let primary_container = rgb(mode.primary_container);
    let on_primary_container = rgb(mode.on_primary_container);
    let bg = rgb(mode.bg);
    let card = rgb(mode.card);
    let is_mono = preset.id == "monochrome";

    let on_surface = if dark {
        if is_mono {
            rgb("#F4F4F5")
        } else {
            rgb("#E8E6EC")
        }
    } else if is_mono {
        rgb("#18181B")
    } else {
        rgb("#1D1B20")
    };
    let on_surface_variant = if dark {
        if is_mono {
            rgb("#A1A1AA")
        } else {
            rgb("#B9B5C0")
        }
    } else if is_mono {
        rgb("#52525B")
    } else {
        rgb("#524F56")
    };
    let error = if dark { rgb("#F2B8B5") } else { rgb("#B3261E") };
    let on_error = if dark { rgb("#601410") } else { rgb("#FFFFFF") };
    let error_container = if dark { rgb("#8C1D18") } else { rgb("#F9DEDC") };
    let on_error_container = if dark { rgb("#F9DEDC") } else { rgb("#8C1D18") };

    let floating_bg = if dark {
        if is_mono {
            rgb("#2A2A2D")
        } else {
            rgb("#2B2930")
        }
    } else {
        rgb("#FFFFFF")
    };
    let field_bg = if dark { floating_bg } else { rgb("#FFFFFF") };

    let (
        surface_container_lowest,
        surface_container_low,
        surface_container,
        surface_container_high,
        surface_container_highest,
    ) = if dark {
        (
            bg,
            bg,
            card,
            floating_bg,
            mix(floating_bg, on_surface, 0.08),
        )
    } else {
        (card, bg, bg, primary_container, primary_container)
    };
    let outline = mix(on_surface, bg, if dark { 0.40 } else { 0.43 });
    let outline_variant = mix(on_surface, bg, if dark { 0.74 } else { 0.78 });

    ThemePalette {
        primary,
        on_primary,
        primary_container,
        on_primary_container,
        secondary: primary,
        on_secondary: on_primary,
        secondary_container: primary_container,
        on_secondary_container: on_primary_container,
        tertiary: primary,
        on_tertiary: on_primary,
        tertiary_container: primary_container,
        on_tertiary_container: on_primary_container,
        error,
        on_error,
        error_container,
        on_error_container,
        surface: bg,
        surface_container_lowest,
        surface_container_low,
        surface_container,
        surface_container_high,
        surface_container_highest,
        page_bg: bg,
        card_bg: card,
        floating_bg,
        toolbar_bg: bg,
        field_bg,
        on_surface,
        on_surface_variant,
        outline,
        outline_variant,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_thirteen_presets_in_declared_order() {
        assert_eq!(PRESETS.len(), 13);
        assert_eq!(PRESETS[0].id, "cloud_blue");
        assert_eq!(PRESETS[0].name_zh, "云海蓝");
        assert_eq!(PRESETS[12].id, "monochrome");
        assert_eq!(preset_index("monochrome"), 12);
        assert_eq!(preset_id_at(99), "cloud_blue");
        assert_eq!(normalize_preset_id("unknown"), "cloud_blue");
    }

    #[test]
    fn default_cloud_blue_light_and_dark_values_match_spec() {
        let l = resolve_palette("cloud_blue", false);
        assert_eq!(l.primary, [0x5B, 0x72, 0xA4]);
        assert_eq!(l.primary_container, [0xE3, 0xEB, 0xFA]);
        assert_eq!(l.page_bg, [0xF1, 0xF4, 0xF9]);
        assert_eq!(l.card_bg, [0xFF, 0xFF, 0xFF]);
        assert_eq!(l.field_bg, [0xFF, 0xFF, 0xFF]);
        assert_eq!(l.floating_bg, [0xFF, 0xFF, 0xFF]);
        assert_eq!(l.secondary_container, l.primary_container);
        assert_eq!(l.on_surface, [0x1D, 0x1B, 0x20]);
        assert_eq!(l.on_surface_variant, [0x52, 0x4F, 0x56]);

        let d = resolve_palette("cloud_blue", true);
        assert_eq!(d.primary, [0xBA, 0xCD, 0xF7]);
        assert_eq!(d.primary_container, [0x3B, 0x4E, 0x76]);
        assert_eq!(d.page_bg, [0x12, 0x15, 0x1C]);
        assert_eq!(d.card_bg, [0x1E, 0x22, 0x2B]);
        assert_eq!(d.floating_bg, [0x2B, 0x29, 0x30]);
        assert_eq!(d.on_surface, [0xE8, 0xE6, 0xEC]);
        assert_eq!(d.on_surface_variant, [0xB9, 0xB5, 0xC0]);
        assert_eq!(d.error, [0xF2, 0xB8, 0xB5]);
    }

    #[test]
    fn monochrome_is_neutral_and_uses_special_floating_surface() {
        let l = resolve_palette("monochrome", false);
        assert_eq!(l.primary, [0x3F, 0x3F, 0x46]);
        assert_eq!(l.on_surface, [0x18, 0x18, 0x1B]);
        assert_eq!(l.on_surface_variant, [0x52, 0x52, 0x5B]);
        let d = resolve_palette("monochrome", true);
        assert_eq!(d.on_surface, [0xF4, 0xF4, 0xF5]);
        assert_eq!(d.on_surface_variant, [0xA1, 0xA1, 0xAA]);
        assert_eq!(d.floating_bg, [0x2A, 0x2A, 0x2D]);
        assert_eq!(d.card_bg, [0x1E, 0x1E, 0x1E]);
        assert_eq!(d.primary_container, [0x2E, 0x2E, 0x32]);
    }

    #[test]
    fn theme_mode_normalization() {
        assert_eq!(normalize_theme_mode("light"), "light");
        assert_eq!(normalize_theme_mode("DARK"), "dark");
        assert_eq!(normalize_theme_mode("bogus"), "system");
        assert_eq!(theme_mode_index("dark"), 2);
        assert_eq!(theme_mode_at(1), "light");
    }
}

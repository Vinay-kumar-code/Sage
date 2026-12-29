use crate::contracts::{ThemeMode, DEFAULT_ACCENT};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePalette {
    pub version: u32,
    pub mode: ThemeMode,
    pub accent: String,
    pub accent_hover: String,
    pub accent_active: String,
    pub accent_soft: String,
    pub accent_border: String,
    pub accent_focus: String,
    pub on_accent: String,
    pub contrast_ratio_on_accent: f64,
    pub css_vars: BTreeMap<String, String>,
}

pub fn parse_hex_color(input: &str) -> Option<Rgb> {
    let trimmed = input.trim().trim_start_matches('#');
    if !trimmed.as_bytes().iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    match trimmed.len() {
        3 => {
            let mut chars = trimmed.chars();
            let r = u8::from_str_radix(&format!("{0}{0}", chars.next()?), 16).ok()?;
            let g = u8::from_str_radix(&format!("{0}{0}", chars.next()?), 16).ok()?;
            let b = u8::from_str_radix(&format!("{0}{0}", chars.next()?), 16).ok()?;
            Some(Rgb { r, g, b })
        }
        6 => {
            let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
            let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
            let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
            Some(Rgb { r, g, b })
        }
        _ => None,
    }
}

pub fn rgb_to_hex(rgb: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b)
}

fn channel_luminance(c: u8) -> f64 {
    let s = c as f64 / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(rgb: Rgb) -> f64 {
    0.2126 * channel_luminance(rgb.r)
        + 0.7152 * channel_luminance(rgb.g)
        + 0.0722 * channel_luminance(rgb.b)
}

pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| ((x as f64) * (1.0 - t) + (y as f64) * t).round().clamp(0.0, 255.0) as u8;
    Rgb {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
    }
}

pub fn derive_palette(accent_hex: &str, mode: ThemeMode, version: u32) -> ThemePalette {
    let base = parse_hex_color(accent_hex)
        .unwrap_or_else(|| parse_hex_color(DEFAULT_ACCENT).expect("valid default accent"));

    let dark_ink = Rgb { r: 10, g: 16, b: 14 };
    let light_ink = Rgb { r: 255, g: 255, b: 255 };

    let cr_dark = contrast_ratio(base, dark_ink);
    let cr_light = contrast_ratio(base, light_ink);
    let (on_accent_rgb, cr) = if cr_dark >= cr_light {
        (dark_ink, cr_dark)
    } else {
        (light_ink, cr_light)
    };

    let (hover, active, soft_css, border_css, focus_css) = match mode {
        ThemeMode::Dark => (
            mix(base, light_ink, 0.14),
            mix(base, dark_ink, 0.18),
            format!("rgba({}, {}, {}, 0.16)", base.r, base.g, base.b),
            format!("rgba({}, {}, {}, 0.42)", base.r, base.g, base.b),
            format!("rgba({}, {}, {}, 0.55)", base.r, base.g, base.b),
        ),
        ThemeMode::Light => (
            mix(base, dark_ink, 0.12),
            mix(base, dark_ink, 0.24),
            format!("rgba({}, {}, {}, 0.14)", base.r, base.g, base.b),
            format!("rgba({}, {}, {}, 0.45)", base.r, base.g, base.b),
            format!("rgba({}, {}, {}, 0.50)", base.r, base.g, base.b),
        ),
        ThemeMode::HighContrast => (
            mix(base, light_ink, 0.22),
            mix(base, dark_ink, 0.10),
            format!("rgba({}, {}, {}, 0.28)", base.r, base.g, base.b),
            rgb_to_hex(base),
            rgb_to_hex(light_ink),
        ),
    };

    let accent = rgb_to_hex(base);
    let accent_hover = rgb_to_hex(hover);
    let accent_active = rgb_to_hex(active);
    let on_accent = rgb_to_hex(on_accent_rgb);

    let mut css_vars = BTreeMap::new();
    css_vars.insert("--sage-accent".to_string(), accent.clone());
    css_vars.insert("--sage-accent-hover".to_string(), accent_hover.clone());
    css_vars.insert("--sage-accent-active".to_string(), accent_active.clone());
    css_vars.insert("--sage-accent-soft".to_string(), soft_css.clone());
    css_vars.insert("--sage-accent-border".to_string(), border_css.clone());
    css_vars.insert("--sage-accent-focus".to_string(), focus_css.clone());
    css_vars.insert("--sage-on-accent".to_string(), on_accent.clone());
    css_vars.insert(
        "--sage-accent-rgb".to_string(),
        format!("{}, {}, {}", base.r, base.g, base.b),
    );

    ThemePalette {
        version,
        mode,
        accent,
        accent_hover,
        accent_active,
        accent_soft: soft_css,
        accent_border: border_css,
        accent_focus: focus_css,
        on_accent,
        contrast_ratio_on_accent: (cr * 100.0).round() / 100.0,
        css_vars,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sage_accent_is_readable() {
        let palette = derive_palette("#58B994", ThemeMode::Dark, 1);
        assert_eq!(palette.accent, "#58B994");
        assert!(palette.contrast_ratio_on_accent >= 4.5);
        assert_eq!(palette.css_vars.get("--sage-accent").unwrap(), "#58B994");
    }

    #[test]
    fn parses_short_and_long_hex() {
        assert_eq!(parse_hex_color("#0f8"), Some(Rgb { r: 0, g: 255, b: 136 }));
        assert_eq!(parse_hex_color("58b994"), Some(Rgb { r: 88, g: 185, b: 148 }));
        assert_eq!(parse_hex_color("invalid"), None);
    }

    #[test]
    fn dark_accent_uses_light_text() {
        let palette = derive_palette("#1E3A8A", ThemeMode::Dark, 2);
        assert_eq!(palette.on_accent, "#FFFFFF");
    }
    #[test]
    fn invalid_unicode_color_falls_back_without_slicing_a_code_point() {
        assert!(parse_hex_color("aé123").is_none());
        assert!(parse_hex_color("+1+2+3").is_none());
    }
}

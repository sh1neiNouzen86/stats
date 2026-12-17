use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let h = hex.trim().strip_prefix('#')?;
        if h.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn to_u32(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub fn mix(self, other: Self, factor: f32) -> Self {
        let f = factor.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| ((a as f32) * (1.0 - f) + (b as f32) * f).round() as u8;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
        }
    }

    pub fn relative_luminance(self) -> f64 {
        let lin = |c: u8| {
            let v = c as f64 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }
}

#[derive(Debug, Clone)]
pub struct OmarchyTheme {
    pub background: RgbColor,
    pub surface: RgbColor,
    pub surface_elevated: RgbColor,
    pub border: RgbColor,
    pub foreground: RgbColor,
    pub muted: RgbColor,
    pub accent: RgbColor,
    pub accent_foreground: RgbColor,
    pub red: RgbColor,
    pub green: RgbColor,
    pub yellow: RgbColor,
    pub blue: RgbColor,
    pub cyan: RgbColor,
    pub magenta: RgbColor,
    pub light: bool,
}

impl Default for OmarchyTheme {
    fn default() -> Self {
        let bg = RgbColor::new(0x0e, 0x0e, 0x10);
        let fg = RgbColor::new(0xe6, 0xe6, 0xe9);
        let accent = RgbColor::new(0xff, 0xd6, 0x0a);
        Self {
            background: bg,
            surface: bg.mix(fg, 0.06),
            surface_elevated: bg.mix(fg, 0.11),
            border: bg.mix(fg, 0.18),
            foreground: fg,
            muted: bg.mix(fg, 0.56),
            accent,
            accent_foreground: RgbColor::new(0x00, 0x00, 0x00),
            red: RgbColor::new(0xf7, 0x76, 0x8e),
            green: RgbColor::new(0x9e, 0xce, 0x6a),
            yellow: RgbColor::new(0xe0, 0xaf, 0x68),
            blue: RgbColor::new(0x7a, 0xa2, 0xf7),
            cyan: RgbColor::new(0x7d, 0xcf, 0xff),
            magenta: RgbColor::new(0xbb, 0x9a, 0xf7),
            light: false,
        }
    }
}

impl OmarchyTheme {
    pub fn load_live() -> Self {
        let Some(home) = std::env::var_os("HOME") else {
            return Self::default();
        };
        let path = PathBuf::from(home).join(".local/state/omarchy/current/theme/colors.toml");
        Self::from_colors_toml(&path).unwrap_or_default()
    }

    pub fn from_colors_toml(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        let mut map: HashMap<String, RgbColor> = HashMap::new();
        let mut mode: Option<String> = None;

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k_part, v_part)) = line.split_once('=') else {
                continue;
            };
            let key = k_part.trim().to_ascii_lowercase();
            // Strip inline comments after hex or quoted value
            let val_clean = v_part.trim();
            let token = if let Some(rest) = val_clean.strip_prefix('"') {
                rest.split('"').next().unwrap_or("")
            } else if let Some(rest) = val_clean.strip_prefix('\'') {
                rest.split('\'').next().unwrap_or("")
            } else {
                val_clean.split_whitespace().next().unwrap_or("")
            };

            if key == "mode" || key == "theme_type" {
                mode = Some(token.to_ascii_lowercase());
            } else if let Some(rgb) = RgbColor::from_hex(token) {
                map.insert(key, rgb);
            }
        }

        if map.is_empty() {
            return None;
        }

        let pick = |keys: &[&str], fallback: RgbColor| -> RgbColor {
            for k in keys {
                if let Some(&c) = map.get(*k) {
                    return c;
                }
            }
            fallback
        };

        let def = Self::default();
        let background = pick(&["background", "bg", "color0"], def.background);
        let foreground = pick(&["foreground", "fg", "color7"], def.foreground);
        let accent = pick(&["accent", "blue", "color4"], def.accent);
        let red = pick(&["red", "color1"], def.red);
        let green = pick(&["green", "color2"], def.green);
        let yellow = pick(&["yellow", "orange", "color3"], def.yellow);
        let blue = pick(&["blue", "color4"], def.blue);
        let magenta = pick(&["magenta", "purple", "color5"], def.magenta);
        let cyan = pick(&["cyan", "color6"], def.cyan);

        let light = match mode.as_deref() {
            Some("light") => true,
            Some("dark") => false,
            _ => {
                if path.parent().is_some_and(|p| p.join("light.mode").exists()) {
                    true
                } else {
                    (background.r as u16 + background.g as u16 + background.b as u16) > 382
                }
            }
        };

        let surface = background.mix(foreground, if light { 0.05 } else { 0.06 });
        let surface_elevated = background.mix(foreground, if light { 0.09 } else { 0.11 });
        let border = background.mix(foreground, if light { 0.16 } else { 0.18 });
        let muted = background.mix(foreground, 0.56);
        let accent_foreground = if accent.relative_luminance() > 0.179 {
            RgbColor::new(0x00, 0x00, 0x00)
        } else {
            RgbColor::new(0xff, 0xff, 0xff)
        };

        Some(Self {
            background,
            surface,
            surface_elevated,
            border,
            foreground,
            muted,
            accent,
            accent_foreground,
            red,
            green,
            yellow,
            blue,
            cyan,
            magenta,
            light,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_and_mixes() {
        let c = RgbColor::from_hex("#7aa2f7").unwrap();
        assert_eq!(c, RgbColor::new(0x7a, 0xa2, 0xf7));
        assert_eq!(c.to_u32(), 0x7aa2f7);
    }
}

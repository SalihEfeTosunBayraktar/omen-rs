use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

use crate::config::ThemePalette;

const CHANNEL_MAX: f32 = 255.0;
const HEX_RGB_LEN: usize = 6;

// Normalized RGBA color, directly usable by Direct2D
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    // Parses `#RRGGBB`; invalid input yields opaque magenta so mistakes are visible, not fatal
    pub fn from_hex(raw: &str) -> Self {
        let hex = raw.trim().trim_start_matches('#');
        let byte = |i: usize| hex.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok());
        match (hex.len() == HEX_RGB_LEN, byte(0), byte(2), byte(4)) {
            (true, Some(r), Some(g), Some(b)) => Self::rgb8(r, g, b),
            _ => Self::rgb8(255, 0, 255),
        }
    }

    pub fn rgb8(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: f32::from(r) / CHANNEL_MAX,
            g: f32::from(g) / CHANNEL_MAX,
            b: f32::from(b) / CHANNEL_MAX,
            a: 1.0,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a: a.clamp(0.0, 1.0), ..self }
    }

    pub fn to_u8(self) -> (u8, u8, u8) {
        let ch = |v: f32| (v.clamp(0.0, 1.0) * CHANNEL_MAX).round() as u8;
        (ch(self.r), ch(self.g), ch(self.b))
    }

    pub fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r, g: self.g, b: self.b, a: self.a }
    }
}

// Theme palette resolved once per theme change: neutral base + a single accent
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub background: Rgba,
    pub surface: Rgba,
    pub card: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
}

impl Palette {
    pub fn from_theme(p: &ThemePalette) -> Self {
        Self {
            is_dark: p.is_dark,
            background: Rgba::from_hex(&p.background),
            surface: Rgba::from_hex(&p.surface),
            card: Rgba::from_hex(&p.card),
            border: Rgba::from_hex(&p.border),
            accent: Rgba::from_hex(&p.primary),
            text: Rgba::from_hex(&p.text_primary),
            muted: Rgba::from_hex(&p.text_muted),
            warning: Rgba::from_hex(&p.warning),
            danger: Rgba::from_hex(&p.danger),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parses_and_round_trips() {
        assert_eq!(Rgba::from_hex("#FF5C77").to_u8(), (255, 92, 119));
        assert_eq!(Rgba::from_hex("13111A").to_u8(), (19, 17, 26));
    }

    #[test]
    fn invalid_hex_is_visible_magenta() {
        assert_eq!(Rgba::from_hex("#12").to_u8(), (255, 0, 255));
        assert_eq!(Rgba::from_hex("#GGHHII").to_u8(), (255, 0, 255));
    }
}

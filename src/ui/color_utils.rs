use egui::Color32;

const SRGB_MAX: f64 = 255.0;
const SRGB_THRESHOLD: f64 = 0.03928;
const SRGB_LINEAR_DIV: f64 = 12.92;
const SRGB_OFFSET: f64 = 0.055;
const SRGB_SCALE: f64 = 1.055;
const SRGB_GAMMA: f64 = 2.4;
const LUM_R: f64 = 0.2126;
const LUM_G: f64 = 0.7152;
const LUM_B: f64 = 0.0722;
const CONTRAST_OFFSET: f64 = 0.05;

// #RRGGBB hex metnini Color32 değerine çevirir / Converts validated #RRGGBB string into Color32
pub fn parse_hex_color(hex: &str) -> Color32 {
    let trimmed = hex.trim_start_matches('#');
    if trimmed.len() == 6 {
        let r = u8::from_str_radix(&trimmed[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&trimmed[2..4], 16).unwrap_or(0);
        let b = u8::from_str_radix(&trimmed[4..6], 16).unwrap_or(0);
        return Color32::from_rgb(r, g, b);
    }
    Color32::BLACK
}

// Renk üzerine opaklık uygular / Applies explicit alpha channel to an RGB Color32
pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

// Yarı saydam ön plan rengini opak arka planla alfa-karıştırır / Alpha-composites fg over opaque bg
pub fn blend_over(fg: Color32, bg: Color32) -> Color32 {
    let a = (fg.a() as f64) / SRGB_MAX;
    let inv = 1.0 - a;
    let r = ((fg.r() as f64) * a + (bg.r() as f64) * inv).round() as u8;
    let g = ((fg.g() as f64) * a + (bg.g() as f64) * inv).round() as u8;
    let b = ((fg.b() as f64) * a + (bg.b() as f64) * inv).round() as u8;
    Color32::from_rgb(r, g, b)
}

// WCAG 2.1 göreli parlaklık hesabı / Computes WCAG 2.1 relative luminance for contrast audits
pub fn relative_luminance(color: Color32) -> f64 {
    let r = linearize_channel(color.r());
    let g = linearize_channel(color.g());
    let b = linearize_channel(color.b());
    LUM_R * r + LUM_G * g + LUM_B * b
}

// İki renk arasındaki WCAG kontrast oranını hesaplar / Computes WCAG contrast ratio between two colors
pub fn contrast_ratio(fg: Color32, bg: Color32) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (bright, dark) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (bright + CONTRAST_OFFSET) / (dark + CONTRAST_OFFSET)
}

fn linearize_channel(channel: u8) -> f64 {
    let srgb = (channel as f64) / SRGB_MAX;
    if srgb <= SRGB_THRESHOLD {
        srgb / SRGB_LINEAR_DIV
    } else {
        ((srgb + SRGB_OFFSET) / SRGB_SCALE).powf(SRGB_GAMMA)
    }
}

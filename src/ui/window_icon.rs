use egui::{Color32, IconData};

use crate::config::theme::{ThemeConfig, ThemePalette};
use crate::ui::color_utils::parse_hex_color;

const ICON_SIZE: u32 = 64;
const BASE_ICON_SIZE: f32 = 64.0;
const BADGE_INSET: f32 = 1.5;
const CORNER_RADIUS: f32 = 13.0;
const RIM_DEPTH: f32 = 2.0;
const RIM_BLEND_STRENGTH: f32 = 0.45;
const OUTER_DIAMOND_RADIUS: f32 = 22.0;
const OUTER_STROKE_HALF: f32 = 2.55;
const INNER_DIAMOND_RADIUS: f32 = 13.0;
const INNER_STROKE_HALF: f32 = 1.65;
const CORE_SPARK_RADIUS: f32 = 5.4;
const CORE_HIGHLIGHT_MIX: f32 = 0.28;
const GLOW_FALLOFF_RADIUS: f32 = 8.0;
const GLOW_MAX_STRENGTH: f32 = 0.22;
const GRADIENT_SPAN: f32 = 46.0;
const ALPHA_OPAQUE: u8 = 255;
const RGBA_BYTES_PER_PIXEL: usize = 4;
const BASE_AA_HALF_PX: f32 = 0.75;

struct IconColors {
    bg_edge: Color32,
    bg_center: Color32,
    rim: Color32,
    accent_start: Color32,
    accent_end: Color32,
    highlight: Color32,
}

impl IconColors {
    fn from_palette(palette: &ThemePalette) -> Self {
        let accent_start = parse_hex_color(&palette.primary);
        let border = parse_hex_color(&palette.border);
        Self {
            bg_edge: parse_hex_color(&palette.background),
            bg_center: parse_hex_color(&palette.card),
            rim: lerp_color(border, accent_start, RIM_BLEND_STRENGTH),
            accent_start,
            accent_end: parse_hex_color(&palette.chart_gpu),
            highlight: parse_hex_color(&palette.text_primary),
        }
    }
}

// Varsayılan Omen elmas amblemini 64x64 RGBA pencere ikonuna çizer / Builds 64x64 RGBA window icon
pub fn build_window_icon(theme: &ThemeConfig) -> IconData {
    let rgba = build_window_icon_rgba(theme, ICON_SIZE);
    IconData {
        rgba,
        width: ICON_SIZE,
        height: ICON_SIZE,
    }
}

// Omen elmas amblemini istenen boyutta anti-aliased RGBA tampona çizer / Rasterizes Omen diamond RGBA at size
pub fn build_window_icon_rgba(theme: &ThemeConfig, size: u32) -> Vec<u8> {
    if size == 0 {
        return Vec::new();
    }
    let colors = IconColors::from_palette(theme.default_palette());
    let scale = BASE_ICON_SIZE / (size as f32);
    let half = BASE_ICON_SIZE * 0.5;
    let aa_width = BASE_AA_HALF_PX * scale;
    let mut rgba = Vec::with_capacity((size as usize) * (size as usize) * RGBA_BYTES_PER_PIXEL);

    for py in 0..size {
        for px in 0..size {
            let x = (px as f32 + 0.5) * scale - half;
            let y = (py as f32 + 0.5) * scale - half;
            let pixel = sample_logo_pixel(x, y, half, aa_width, &colors);
            rgba.extend_from_slice(&pixel);
        }
    }
    rgba
}

fn sample_logo_pixel(
    x: f32,
    y: f32,
    half: f32,
    aa_width: f32,
    colors: &IconColors,
) -> [u8; 4] {
    let badge_half = half - BADGE_INSET;
    let box_sdf = rounded_box_sdf(x, y, badge_half, CORNER_RADIUS);
    if box_sdf > aa_width {
        return [0, 0, 0, 0];
    }
    let radial = (x.hypot(y) / badge_half).clamp(0.0, 1.0);
    let mut base = lerp_color(colors.bg_center, colors.bg_edge, radial);
    let rim_mix = smooth_range(box_sdf, -RIM_DEPTH, -RIM_DEPTH + aa_width);
    base = lerp_color(base, colors.rim, rim_mix * RIM_BLEND_STRENGTH);

    let grad_t = ((x + y) / GRADIENT_SPAN + 0.5).clamp(0.0, 1.0);
    let accent = lerp_color(colors.accent_start, colors.accent_end, grad_t);
    let outer_ring = diamond_sdf(x, y, OUTER_DIAMOND_RADIUS).abs();
    let glow = (1.0 - (outer_ring / GLOW_FALLOFF_RADIUS).clamp(0.0, 1.0)).powi(2) * GLOW_MAX_STRENGTH;
    base = lerp_color(base, accent, glow);

    let ring_cov = ring_coverage(outer_ring, OUTER_STROKE_HALF, aa_width)
        .max(ring_coverage(diamond_sdf(x, y, INNER_DIAMOND_RADIUS).abs(), INNER_STROKE_HALF, aa_width));
    let core_cov = fill_coverage(diamond_sdf(x, y, CORE_SPARK_RADIUS), aa_width);
    let color = lerp_color(base, accent, ring_cov);
    let spark_color = lerp_color(accent, colors.highlight, CORE_HIGHLIGHT_MIX);
    let final_rgb = lerp_color(color, spark_color, core_cov);
    let alpha = (fill_coverage(box_sdf, aa_width) * f32::from(ALPHA_OPAQUE)).round() as u8;
    [final_rgb.r(), final_rgb.g(), final_rgb.b(), alpha]
}

fn ring_coverage(abs_dist: f32, half_stroke: f32, aa_width: f32) -> f32 {
    ((half_stroke + aa_width - abs_dist) / (aa_width * 2.0)).clamp(0.0, 1.0)
}

fn fill_coverage(sdf: f32, aa_width: f32) -> f32 {
    ((aa_width - sdf) / (aa_width * 2.0)).clamp(0.0, 1.0)
}

fn smooth_range(value: f32, edge0: f32, edge1: f32) -> f32 {
    let span = (edge1 - edge0).max(f32::EPSILON);
    ((value - edge0) / span).clamp(0.0, 1.0)
}

fn rounded_box_sdf(x: f32, y: f32, half: f32, radius: f32) -> f32 {
    let qx = x.abs() - (half - radius);
    let qy = y.abs() - (half - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

fn diamond_sdf(x: f32, y: f32, radius: f32) -> f32 {
    (x.abs() + y.abs() - radius) * std::f32::consts::FRAC_1_SQRT_2
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from_rgb(
        lerp_u8(a.r(), b.r(), t),
        lerp_u8(a.g(), b.g(), t),
        lerp_u8(a.b(), b.b(), t),
    )
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

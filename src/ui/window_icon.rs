use egui::IconData;

use crate::config::theme::ThemeConfig;

const ICON_SIZE: u32 = 64;
const DIAMOND_RADIUS_RATIO: f32 = 0.42;
const V_HALF_WIDTH_RATIO: f32 = 0.135;
const V_TOP_Y_OFFSET_RATIO: f32 = -0.105;
const V_BOTTOM_Y_OFFSET_RATIO: f32 = 0.16;
const STROKE_WIDTH_RATIO: f32 = 0.088;
const MIN_STROKE_PX: f32 = 1.45;
const AA_HALF_PX: f32 = 0.55;
const WHITE_CHANNEL: u8 = 255;
const ALPHA_OPAQUE: u8 = 255;
const RGBA_BYTES_PER_PIXEL: usize = 4;

struct EmblemGeometry {
    center: f32,
    diamond_radius: f32,
    v_half_width: f32,
    v_top_y: f32,
    v_bottom_y: f32,
    half_stroke: f32,
}

impl EmblemGeometry {
    // Hedef piksel boyutu için elmas ve V çizgi geometrisini ölçekler / Scales diamond + V geometry
    fn for_size(size: u32) -> Self {
        let dim = size as f32;
        let stroke = (dim * STROKE_WIDTH_RATIO).max(MIN_STROKE_PX);
        Self {
            center: dim * 0.5,
            diamond_radius: dim * DIAMOND_RADIUS_RATIO,
            v_half_width: dim * V_HALF_WIDTH_RATIO,
            v_top_y: dim * V_TOP_Y_OFFSET_RATIO,
            v_bottom_y: dim * V_BOTTOM_Y_OFFSET_RATIO,
            half_stroke: stroke * 0.5,
        }
    }
}

// Düz beyaz elmas + V amblemini 64x64 RGBA pencere ikonuna çizer / Builds 64x64 monochrome window icon
pub fn build_window_icon(theme: &ThemeConfig) -> IconData {
    let rgba = build_window_icon_rgba(theme, ICON_SIZE);
    IconData {
        rgba,
        width: ICON_SIZE,
        height: ICON_SIZE,
    }
}

// Saydam zemin üstüne düz beyaz elmas + V amblemini RGBA tampona çizer / Rasterizes white diamond + V
pub fn build_window_icon_rgba(_theme: &ThemeConfig, size: u32) -> Vec<u8> {
    if size == 0 {
        return Vec::new();
    }
    let geom = EmblemGeometry::for_size(size);
    let mut rgba = Vec::with_capacity((size as usize) * (size as usize) * RGBA_BYTES_PER_PIXEL);

    for py in 0..size {
        let dy = (py as f32 + 0.5) - geom.center;
        for px in 0..size {
            let dx = (px as f32 + 0.5) - geom.center;
            let pixel = sample_monochrome_emblem(dx, dy, &geom);
            rgba.extend_from_slice(&pixel);
        }
    }
    rgba
}

fn sample_monochrome_emblem(dx: f32, dy: f32, geom: &EmblemGeometry) -> [u8; 4] {
    // Dört kenarlı elmas simetrik olduğundan birinci bölgeye katlanır / Fold 4 diamond edges to Q1
    let diamond_dist = segment_distance(
        dx.abs(),
        dy.abs(),
        0.0,
        geom.diamond_radius,
        geom.diamond_radius,
        0.0,
    );
    // V harfi yatay simetriktir; sağ kol mesafesi her iki kolu kapsar / Mirror X for both V legs
    let v_dist = segment_distance(
        dx.abs(),
        dy,
        geom.v_half_width,
        geom.v_top_y,
        0.0,
        geom.v_bottom_y,
    );
    let dist = diamond_dist.min(v_dist);
    let cov = stroke_coverage(dist, geom.half_stroke, AA_HALF_PX);
    let alpha = (cov * f32::from(ALPHA_OPAQUE)).round() as u8;
    if alpha == 0 {
        [0, 0, 0, 0]
    } else {
        [WHITE_CHANNEL, WHITE_CHANNEL, WHITE_CHANNEL, alpha]
    }
}

fn stroke_coverage(dist: f32, half_stroke: f32, aa_half: f32) -> f32 {
    ((half_stroke + aa_half - dist) / (aa_half * 2.0)).clamp(0.0, 1.0)
}

fn segment_distance(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let len_sq = abx * abx + aby * aby;
    let t = if len_sq > f32::EPSILON {
        ((apx * abx + apy * aby) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let proj_x = ax + abx * t;
    let proj_y = ay + aby * t;
    (px - proj_x).hypot(py - proj_y)
}

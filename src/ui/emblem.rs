use windows::Win32::Graphics::Direct2D::Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED};
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1PathGeometry};

use crate::ui::color::Rgba;
use crate::ui::d2d::{pt, Canvas};
use crate::ui::geometry::RectF;

// The omen-rs emblem: a flat diamond with a V cut out, in unit space centered on (0, 0)
pub const DIAMOND_RADIUS: f32 = 0.46;
pub const V_HALF_WIDTH: f32 = 0.16;
pub const V_TOP: f32 = -0.12;
pub const V_BOTTOM: f32 = 0.17;
pub const V_STROKE: f32 = 0.1;
// Keeps the V legible at 16 px: never thinner than this many pixels
const MIN_STROKE_PX: f32 = 1.6;
const SUPERSAMPLE: usize = 4;
const TILE_RADIUS: f32 = 0.22;
const TILE_EMBLEM_SCALE: f32 = 0.72;

fn segment_distance(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (px - a.0 - t * dx).hypot(py - a.1 - t * dy)
}

// True when the unit-space point lies on the emblem (inside the diamond, outside the V)
pub fn emblem_hit(x: f32, y: f32, half_stroke: f32) -> bool {
    if x.abs() + y.abs() > DIAMOND_RADIUS {
        return false;
    }
    let bottom = (0.0, V_BOTTOM);
    let d = segment_distance(x, y, (-V_HALF_WIDTH, V_TOP), bottom).min(segment_distance(x, y, (V_HALF_WIDTH, V_TOP), bottom));
    d > half_stroke
}

fn tile_hit(x: f32, y: f32) -> bool {
    let inner = 0.5 - TILE_RADIUS;
    let (qx, qy) = ((x.abs() - inner).max(0.0), (y.abs() - inner).max(0.0));
    qx.hypot(qy) <= TILE_RADIUS
}

// Supersampled coverage (0..1) of `hit` over every pixel of a `size` x `size` raster
fn coverage(size: usize, hit: impl Fn(f32, f32) -> bool) -> Vec<f32> {
    let n = SUPERSAMPLE as f32;
    let mut out = vec![0.0; size * size];
    for (i, cell) in out.iter_mut().enumerate() {
        let (px, py) = ((i % size) as f32, (i / size) as f32);
        let mut hits = 0u32;
        for s in 0..SUPERSAMPLE * SUPERSAMPLE {
            let sx = (px + ((s % SUPERSAMPLE) as f32 + 0.5) / n) / size as f32 - 0.5;
            let sy = (py + ((s / SUPERSAMPLE) as f32 + 0.5) / n) / size as f32 - 0.5;
            hits += u32::from(hit(sx, sy));
        }
        *cell = hits as f32 / (n * n);
    }
    out
}

fn half_stroke_for(size: usize, scale: f32) -> f32 {
    (V_STROKE * 0.5).max(MIN_STROKE_PX * 0.5 / (size as f32 * scale))
}

// Monochrome emblem as straight RGBA bytes (tray icon, colored by taskbar theme)
pub fn emblem_rgba(size: usize, color: Rgba) -> Vec<u8> {
    let half = half_stroke_for(size, 1.0);
    let (r, g, b) = color.to_u8();
    coverage(size, |x, y| emblem_hit(x, y, half))
        .into_iter()
        .flat_map(|a| [r, g, b, (a * 255.0).round() as u8])
        .collect()
}

// App icon as straight RGBA bytes: rounded dark tile with the accent emblem
pub fn tile_rgba(size: usize, tile: Rgba, accent: Rgba) -> Vec<u8> {
    let half = half_stroke_for(size, TILE_EMBLEM_SCALE);
    let s = TILE_EMBLEM_SCALE;
    let tile_cov = coverage(size, tile_hit);
    let mark_cov = coverage(size, |x, y| emblem_hit(x / s, y / s, half));
    let (tr, tg, tb) = tile.to_u8();
    let (ar, ag, ab) = accent.to_u8();
    let mix = |t: u8, a: u8, k: f32| (f32::from(t) * (1.0 - k) + f32::from(a) * k).round() as u8;
    tile_cov
        .iter()
        .zip(mark_cov)
        .flat_map(|(tc, mc)| [mix(tr, ar, mc), mix(tg, ag, mc), mix(tb, ab, mc), (tc * 255.0).round() as u8])
        .collect()
}

// Converts straight RGBA to premultiplied BGRA u32 pixels for a DIB section
pub fn to_premultiplied_bgra(rgba: &[u8]) -> Vec<u32> {
    rgba.as_chunks::<4>().0.iter()
        .map(|p| {
            let a = u32::from(p[3]);
            let pm = |c: u8| u32::from(c) * a / 255;
            (a << 24) | (pm(p[0]) << 16) | (pm(p[1]) << 8) | pm(p[2])
        })
        .collect()
}

fn diamond_geometry(factory: &ID2D1Factory, r: RectF) -> Option<ID2D1PathGeometry> {
    let geo = unsafe { factory.CreatePathGeometry() }.ok()?;
    let sink = unsafe { geo.Open() }.ok()?;
    let (cx, cy, k) = (r.center_x(), r.center_y(), r.width() * DIAMOND_RADIUS);
    unsafe {
        sink.BeginFigure(pt(cx, cy - k), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&[pt(cx + k, cy), pt(cx, cy + k), pt(cx - k, cy)]);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;
    }
    Some(geo)
}

// Header logo drawn with Direct2D: accent diamond, V cut in the surface color
pub fn draw_emblem(c: &Canvas<'_>, r: RectF, accent: Rgba, cut: Rgba) {
    let Ok(factory) = (unsafe { c.rt.GetFactory() }) else { return };
    if let Some(geo) = diamond_geometry(&factory, r) {
        let color = accent.to_d2d();
        unsafe {
            c.brush.SetColor(&color);
            c.rt.FillGeometry(&geo, c.brush, None);
        }
    }
    let map = |x: f32, y: f32| (r.center_x() + x * r.width(), r.center_y() + y * r.height());
    let stroke = (V_STROKE * r.width()).max(1.5);
    let bottom = map(0.0, V_BOTTOM);
    c.line(map(-V_HALF_WIDTH, V_TOP), bottom, stroke, cut.to_d2d());
    c.line(map(V_HALF_WIDTH, V_TOP), bottom, stroke, cut.to_d2d());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emblem_center_column_is_cut_by_the_v() {
        assert!(!emblem_hit(0.0, V_BOTTOM, 0.05));
        assert!(emblem_hit(0.0, -0.3, 0.05));
        assert!(!emblem_hit(0.45, 0.45, 0.05));
    }

    #[test]
    fn tray_raster_at_16px_has_solid_pixels_and_a_visible_cut() {
        let rgba = emblem_rgba(16, Rgba::rgb8(255, 255, 255));
        let alpha: Vec<u8> = rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        assert!(alpha.iter().filter(|a| **a == 255).count() > 40);
        let center_row = &alpha[10 * 16..11 * 16];
        assert!(center_row[7] < 200 || center_row[8] < 200);
    }

    #[test]
    fn premultiplied_conversion_scales_color_by_alpha() {
        assert_eq!(to_premultiplied_bgra(&[255, 0, 0, 128]), vec![0x8080_0000]);
    }
}

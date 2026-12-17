use crate::config::LayoutTokens;
use crate::ui::color::{Palette, Rgba};
use crate::ui::d2d::Canvas;
use crate::ui::draw_curve::draw_curve;
use crate::ui::emblem::draw_emblem;
use crate::ui::geometry::RectF;
use crate::ui::items::{Align, HitTarget, Item, Kind, Layout, TextStyle, Tone};
use crate::ui::state::UiState;

const DISABLED_ALPHA: f32 = 0.4;
const HOVER_ALPHA: f32 = 0.55;
const BANNER_FILL_ALPHA: f32 = 0.12;
const BANNER_STROKE_ALPHA: f32 = 0.35;
const SWATCH_RING_GAP: f32 = 3.0;

// Everything one frame needs besides the item list
pub struct Frame<'a> {
    pub canvas: Canvas<'a>,
    pub palette: &'a Palette,
    pub t: &'a LayoutTokens,
    pub hover: Option<HitTarget>,
    pub state: &'a UiState,
}

impl Frame<'_> {
    pub fn tone(&self, tone: Tone) -> Rgba {
        let p = self.palette;
        match tone {
            Tone::Primary => p.text,
            Tone::Muted => p.muted,
            Tone::Accent => p.accent,
            Tone::Warning => p.warning,
            Tone::Danger => p.danger,
        }
    }

    fn hovered(&self, item: &Item) -> bool {
        item.enabled && item.target.is_some() && item.target == self.hover
    }
}

pub fn draw_frame(f: &Frame<'_>, layout: &Layout) {
    unsafe { f.canvas.rt.Clear(Some(&f.palette.surface.to_d2d())) };
    let frame = RectF::from_xywh(0.5, 0.5, layout.width - 1.0, layout.height - 1.0);
    f.canvas.stroke_round(frame, f.t.corner_radius, f.t.stroke, f.palette.border.to_d2d());
    for item in &layout.items {
        draw_item(f, item);
    }
}

fn dim(color: Rgba, enabled: bool) -> Rgba {
    if enabled { color } else { color.with_alpha(color.a * DISABLED_ALPHA) }
}

fn draw_item(f: &Frame<'_>, item: &Item) {
    let (c, p, r) = (&f.canvas, f.palette, item.rect);
    match &item.kind {
        Kind::Card => {
            c.fill_round(r, f.t.corner_radius, p.card.to_d2d());
            c.stroke_round(r, f.t.corner_radius, f.t.stroke, p.border.to_d2d());
        }
        Kind::Banner(tone) => {
            let col = f.tone(*tone);
            c.fill_round(r, f.t.control_radius, col.with_alpha(BANNER_FILL_ALPHA).to_d2d());
            c.stroke_round(r, f.t.control_radius, f.t.stroke, col.with_alpha(BANNER_STROKE_ALPHA).to_d2d());
        }
        Kind::Hairline => c.line((r.left, r.top), (r.right, r.top), f.t.stroke, p.border.to_d2d()),
        Kind::Logo => draw_emblem(c, r, p.accent, p.surface),
        Kind::Track => c.fill_round(r, f.t.control_radius, p.background.to_d2d()),
        Kind::Text { text, style, tone, align } => {
            c.text(r, text, *style, *align, dim(f.tone(*tone), item.enabled).to_d2d());
        }
        Kind::Curve => draw_curve(f, r, item.enabled),
        _ => draw_control(f, item),
    }
}

fn draw_control(f: &Frame<'_>, item: &Item) {
    let (c, p, r, on) = (&f.canvas, f.palette, item.rect, item.enabled);
    let hover = f.hovered(item);
    match &item.kind {
        Kind::Segment { text, selected } => draw_segment(f, item, text, *selected),
        Kind::Chip { text, selected, swatch } => draw_chip(f, item, text, *selected, swatch.as_deref()),
        Kind::IconButton { glyph, active, tone } => {
            if hover {
                c.fill_round(r, f.t.control_radius, p.border.with_alpha(HOVER_ALPHA).to_d2d());
            }
            let col = if *active { p.accent } else { f.tone(*tone) };
            c.text(r, glyph, TextStyle::Glyph, Align::Center, dim(col, on).to_d2d());
        }
        Kind::TextButton { text, tone } => {
            let fill = if hover { p.border } else { p.card };
            c.fill_round(r, f.t.control_radius, fill.to_d2d());
            c.stroke_round(r, f.t.control_radius, f.t.stroke, p.border.to_d2d());
            c.text(r, text, TextStyle::Caption, Align::Center, dim(f.tone(*tone), on).to_d2d());
        }
        Kind::Swatch { color, selected } => draw_swatch(f, item, *color, *selected),
        Kind::Toggle { on: state } => draw_toggle(f, r, *state, on),
        Kind::Slider { ratio } => draw_slider(f, r, *ratio, on),
        Kind::Input { text, placeholder } => draw_input(f, r, text, placeholder),
        _ => {}
    }
}

// Selected segment: neutral lifted pill with accent text (contrast-checked for every theme in tests)
fn draw_segment(f: &Frame<'_>, item: &Item, text: &str, selected: bool) {
    let (c, p, r, on) = (&f.canvas, f.palette, item.rect, item.enabled);
    let radius = f.t.control_radius - 1.0;
    if selected {
        c.fill_round(r, radius, p.surface.to_d2d());
        c.stroke_round(r, radius, f.t.stroke, p.border.to_d2d());
    } else if f.hovered(item) {
        c.fill_round(r, radius, p.border.with_alpha(HOVER_ALPHA).to_d2d());
    }
    let style = if selected { TextStyle::Strong } else { TextStyle::Body };
    let tone = if selected { p.accent } else { p.muted };
    c.text(r, text, style, Align::Center, dim(tone, on).to_d2d());
}

// Keyboard colour swatch: the colour itself, a hairline edge, an accent ring when selected
fn draw_swatch(f: &Frame<'_>, item: &Item, [r8, g8, b8]: [u8; 3], selected: bool) {
    let (c, p, r) = (&f.canvas, f.palette, item.rect);
    let radius = r.height() * 0.5;
    c.fill_round(r, radius, dim(Rgba::rgb8(r8, g8, b8), item.enabled).to_d2d());
    let edge = if f.hovered(item) { p.muted } else { p.border };
    c.stroke_round(r, radius, f.t.stroke, edge.to_d2d());
    if selected {
        let ring = r.inset(-SWATCH_RING_GAP, -SWATCH_RING_GAP);
        c.stroke_round(ring, ring.height() * 0.5, 2.0, p.accent.to_d2d());
    }
}

fn draw_chip(f: &Frame<'_>, item: &Item, text: &str, selected: bool, swatch: Option<&str>) {
    let (c, p, r) = (&f.canvas, f.palette, item.rect);
    let radius = r.height() * 0.5;
    let fill = if selected { p.accent.with_alpha(f.t.accent_tint_alpha) } else if f.hovered(item) { p.border } else { p.card };
    c.fill_round(r, radius, fill.to_d2d());
    let stroke = if selected { p.accent } else { p.border };
    c.stroke_round(r, radius, f.t.stroke, stroke.to_d2d());
    let mut text_rect = r;
    if let Some(hex) = swatch {
        let dot = r.height() * 0.18;
        c.fill_circle(r.left + f.t.chip_pad, r.center_y(), dot, Rgba::from_hex(hex).to_d2d());
        text_rect.left += dot * 2.0 + 2.0;
    }
    let col = if selected { p.accent } else { p.text };
    c.text(text_rect, text, TextStyle::Caption, Align::Center, dim(col, item.enabled).to_d2d());
}

fn draw_toggle(f: &Frame<'_>, r: RectF, state: bool, enabled: bool) {
    let (c, p) = (&f.canvas, f.palette);
    let radius = r.height() * 0.5;
    let knob_r = radius - 4.0;
    if state {
        c.fill_round(r, radius, dim(p.accent, enabled).to_d2d());
        c.fill_circle(r.right - radius, r.center_y(), knob_r, dim(p.surface, enabled).to_d2d());
    } else {
        c.stroke_round(r.inset(0.5, 0.5), radius, f.t.stroke, dim(p.muted, enabled).to_d2d());
        c.fill_circle(r.left + radius, r.center_y(), knob_r, dim(p.muted, enabled).to_d2d());
    }
}

fn draw_slider(f: &Frame<'_>, r: RectF, ratio: f32, enabled: bool) {
    let (c, p, t) = (&f.canvas, f.palette, f.t);
    let track = RectF::from_xywh(r.left + t.slider_thumb, r.center_y() - t.slider_track * 0.5, r.width() - t.slider_thumb * 2.0, t.slider_track);
    let x = track.left + track.width() * ratio.clamp(0.0, 1.0);
    c.fill_round(track, t.slider_track * 0.5, p.border.to_d2d());
    let filled = RectF { right: x, ..track };
    c.fill_round(filled, t.slider_track * 0.5, dim(p.accent, enabled).to_d2d());
    c.fill_circle(x, r.center_y(), t.slider_thumb, dim(p.accent, enabled).to_d2d());
    c.fill_circle(x, r.center_y(), t.slider_thumb * 0.45, p.surface.to_d2d());
}

fn draw_input(f: &Frame<'_>, r: RectF, text: &str, placeholder: &str) {
    let (c, p) = (&f.canvas, f.palette);
    c.fill_round(r, f.t.control_radius, p.background.to_d2d());
    c.stroke_round(r, f.t.control_radius, f.t.stroke, p.accent.to_d2d());
    let inner = r.inset(8.0, 0.0);
    if text.is_empty() {
        c.text(inner, placeholder, TextStyle::Caption, Align::Left, p.muted.to_d2d());
    } else {
        c.text(inner, &format!("{text}|"), TextStyle::Caption, Align::Left, p.text.to_d2d());
    }
}

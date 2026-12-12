use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::ui::theme_bridge::{with_alpha, ThemeBridge};

const GRID_DIVISIONS: usize = 3;
const GRID_ALPHA: u8 = 55;
const AREA_FILL_ALPHA: u8 = 32;
const CROSSHAIR_ALPHA: u8 = 150;
const MIN_SERIES_POINTS: usize = 2;
const MIN_VALUE_SPAN: f32 = 1.0;
const AXIS_LABEL_INSET: f32 = 4.0;

// Grafik serisi verisi / Single time-series definition for sparkline charts
pub struct ChartSeries<'a> {
    pub label: &'a str,
    pub color: Color32,
    pub values: &'a [f32],
    pub unit: &'a str,
}

// Çok serili canlı çizgi grafiği (Y ekseni etiketleri + fare üstü ipucu) / Live sparkline chart
pub fn sparkline_chart(
    ui: &mut Ui,
    theme: &ThemeBridge,
    title: &str,
    empty_label: &str,
    y_bounds: (f32, f32),
    series: &[ChartSeries<'_>],
) {
    let p = &theme.palette;
    let typo = &theme.config.typography;
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_chart_header(ui, theme, title, series);
        ui.add_space(theme.config.spacing.xs);
        let has_data = series.iter().any(|s| s.values.len() >= MIN_SERIES_POINTS);
        if !has_data {
            ui.label(RichText::new(empty_label).size(typo.caption).color(p.text_muted));
            return;
        }
        let size = Vec2::new(ui.available_width(), theme.config.layout.chart_height);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        paint_chart_frame(ui, theme, rect);
        for item in series {
            paint_series(ui, theme, rect, item.values, y_bounds, item.color);
        }
        let unit = series.first().map_or("", |s| s.unit);
        paint_y_axis_labels(ui, theme, rect, y_bounds, unit);
        paint_hover_tooltip(ui, theme, rect, &response, series);
    });
}

fn render_chart_header(
    ui: &mut Ui,
    theme: &ThemeBridge,
    title: &str,
    series: &[ChartSeries<'_>],
) {
    let typo = &theme.config.typography;
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(title)
                .size(typo.heading_md)
                .color(theme.palette.text_primary)
                .strong(),
        );
        for item in series {
            let latest = item
                .values
                .last()
                .map(|v| format!("{}: {:.1}{}", item.label, v, item.unit))
                .unwrap_or_else(|| format!("{}: --", item.label));
            ui.label(RichText::new(latest).size(typo.caption).color(item.color).strong());
        }
    });
}

fn paint_chart_frame(ui: &Ui, theme: &ThemeBridge, rect: Rect) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme.config.radii.sm as u8);
    let border_stroke = Stroke::new(
        theme.config.layout.stroke_width,
        with_alpha(theme.palette.border, GRID_ALPHA),
    );
    painter.rect_filled(rect, radius, theme.palette.surface);
    painter.rect_stroke(rect, radius, border_stroke, StrokeKind::Inside);
    for idx in 1..GRID_DIVISIONS {
        let frac = (idx as f32) / (GRID_DIVISIONS as f32);
        let y = rect.top() + rect.height() * frac;
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], border_stroke);
    }
}

fn paint_y_axis_labels(
    ui: &Ui,
    theme: &ThemeBridge,
    rect: Rect,
    y_bounds: (f32, f32),
    unit: &str,
) {
    let painter = ui.painter();
    let font = FontId::monospace(theme.config.typography.caption);
    let color = theme.palette.text_muted;
    let max_text = format!("{:.0}{unit}", y_bounds.1);
    let min_text = format!("{:.0}{unit}", y_bounds.0);
    painter.text(
        Pos2::new(rect.left() + AXIS_LABEL_INSET, rect.top() + AXIS_LABEL_INSET),
        Align2::LEFT_TOP,
        max_text,
        font.clone(),
        color,
    );
    painter.text(
        Pos2::new(rect.left() + AXIS_LABEL_INSET, rect.bottom() - AXIS_LABEL_INSET),
        Align2::LEFT_BOTTOM,
        min_text,
        font,
        color,
    );
}

fn paint_hover_tooltip(
    ui: &Ui,
    theme: &ThemeBridge,
    rect: Rect,
    response: &egui::Response,
    series: &[ChartSeries<'_>],
) {
    let Some(pos) = response.hover_pos() else {
        return;
    };
    if !rect.contains(pos) || rect.width() <= 0.0 {
        return;
    }
    let ratio = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let stroke = Stroke::new(
        theme.config.layout.stroke_width,
        with_alpha(theme.palette.text_muted, CROSSHAIR_ALPHA),
    );
    ui.painter()
        .line_segment([Pos2::new(pos.x, rect.top()), Pos2::new(pos.x, rect.bottom())], stroke);
    let lines: Vec<String> = series
        .iter()
        .filter_map(|s| {
            if s.values.is_empty() {
                return None;
            }
            let idx = ((s.values.len() - 1) as f32 * ratio).round() as usize;
            let val = s.values[idx.min(s.values.len() - 1)];
            Some(format!("{}: {:.1}{}", s.label, val, s.unit))
        })
        .collect();
    if !lines.is_empty() {
        response.clone().on_hover_text_at_pointer(lines.join(" · "));
    }
}

fn paint_series(
    ui: &Ui,
    theme: &ThemeBridge,
    rect: Rect,
    values: &[f32],
    y_bounds: (f32, f32),
    color: Color32,
) {
    if values.len() < MIN_SERIES_POINTS {
        return;
    }
    let span = (y_bounds.1 - y_bounds.0).max(MIN_VALUE_SPAN);
    let last_idx = (values.len() - 1) as f32;
    let points: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(idx, val)| {
            let x = rect.left() + (idx as f32 / last_idx) * rect.width();
            let norm = ((val - y_bounds.0) / span).clamp(0.0, 1.0);
            let y = rect.bottom() - norm * rect.height();
            Pos2::new(x, y)
        })
        .collect();
    let painter = ui.painter();
    let fill = with_alpha(color, AREA_FILL_ALPHA);
    // Her ardışık segmenti dışbükey yamuk olarak doldurur / Fills each segment as a valid convex quad
    for pair in points.windows(2) {
        let quad = vec![
            pair[0],
            pair[1],
            Pos2::new(pair[1].x, rect.bottom()),
            Pos2::new(pair[0].x, rect.bottom()),
        ];
        painter.add(egui::Shape::convex_polygon(quad, fill, Stroke::NONE));
    }
    let stroke = Stroke::new(theme.config.layout.chart_stroke_width, color);
    painter.add(egui::Shape::line(points, stroke));
}

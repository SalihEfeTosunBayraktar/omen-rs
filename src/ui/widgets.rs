use egui::{
    pos2, Color32, CornerRadius, Direction, Label, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, WidgetType,
};

pub use crate::ui::chart_widget::{sparkline_chart, ChartSeries};
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::theme_bridge::{with_alpha, ThemeBridge};

const BAR_TRACK_ALPHA: u8 = 45;
const TOGGLE_TRACK_WIDTH: f32 = 40.0;
const TOGGLE_TRACK_HEIGHT: f32 = 22.0;
const TOGGLE_THUMB_INSET: f32 = 3.0;
const FOCUS_RING_MULT: f32 = 2.0;

// Metrik kartı parametreleri / Configuration struct for a reusable KPI metric card
pub struct MetricCardSpec<'a> {
    pub icon: IconId,
    pub title: &'a str,
    pub primary_value: &'a str,
    pub subtitle: &'a str,
    pub accent: Color32,
    pub progress: Option<f32>,
}

// Yuvarlak durum rozeti çizer / Renders a semantic icon+text status pill
pub fn status_pill(ui: &mut Ui, theme: &ThemeBridge, icon: IconId, label: &str, accent: Color32) {
    let rtl = ui.layout().main_dir() == Direction::RightToLeft;
    theme.pill_frame(accent).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
            let text = RichText::new(label)
                .size(theme.config.typography.caption)
                .color(accent)
                .strong();
            let img = tinted_icon(icon, theme.config.layout.icon_sm, accent);
            if rtl {
                ui.label(text);
                ui.add(img);
            } else {
                ui.add(img);
                ui.label(text);
            }
        });
    });
}

// Minimalist sayfa üst başlığı çizer / Renders a minimalist top-level view heading
pub fn page_heading(ui: &mut Ui, theme: &ThemeBridge, title: &str) {
    ui.label(
        RichText::new(title)
            .size(theme.config.typography.heading_lg)
            .color(theme.palette.text_primary)
            .strong(),
    );
    ui.add_space(theme.config.spacing.sm);
}

// Yeniden kullanılabilir KPI metrik kartı / Renders a metric card with icon, value, and optional bar
pub fn metric_card(ui: &mut Ui, theme: &ThemeBridge, spec: &MetricCardSpec<'_>) {
    let p = &theme.palette;
    let typo = &theme.config.typography;
    theme.card_frame().show(ui, |ui| {
        ui.set_min_height(theme.config.layout.card_min_height);
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(spec.icon, theme.config.layout.icon_md, spec.accent));
            ui.add(
                Label::new(
                    RichText::new(spec.title).size(typo.caption).color(p.text_muted).strong(),
                )
                .truncate(),
            );
        });
        ui.add_space(theme.config.spacing.xs);
        ui.add(
            Label::new(
                RichText::new(spec.primary_value)
                    .size(typo.mono_metric)
                    .monospace()
                    .color(p.text_primary)
                    .strong(),
            )
            .truncate(),
        );
        ui.add(
            Label::new(RichText::new(spec.subtitle).size(typo.caption).color(p.text_muted))
                .truncate(),
        )
        .on_hover_text(spec.subtitle);
        if let Some(ratio) = spec.progress {
            ui.add_space(theme.config.spacing.xs);
            progress_bar(ui, theme, ratio, spec.accent);
        }
    });
}

// Erişilebilir aç/kapa anahtarı çizer / Renders WCAG-AA keyboard-accessible toggle switch
pub fn toggle_switch(ui: &mut Ui, theme: &ThemeBridge, checked: bool, label: &str) -> Response {
    ui.horizontal(|ui| {
        let size = Vec2::new(TOGGLE_TRACK_WIDTH, TOGGLE_TRACK_HEIGHT);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), checked, label));
        if ui.is_rect_visible(rect) {
            paint_toggle_track(ui, theme, rect, &resp, checked);
        }
        let text_color = if checked { theme.palette.text_primary } else { theme.palette.text_muted };
        let lbl_resp = ui.add(
            Label::new(RichText::new(label).color(text_color).strong()).sense(Sense::click()),
        );
        resp.union(lbl_resp)
    })
    .inner
}

fn paint_toggle_track(ui: &Ui, theme: &ThemeBridge, rect: Rect, resp: &Response, checked: bool) {
    let how_on = ui.ctx().animate_bool_responsive(resp.id, checked);
    let p = &theme.palette;
    let stroke_w = theme.config.layout.stroke_width;
    let radius = CornerRadius::same((rect.height() * 0.5) as u8);
    let track_fill = if checked { p.primary } else { p.surface };
    let border_color = if checked || resp.hovered() || resp.has_focus() { p.primary } else { p.border };
    let border_w = if resp.has_focus() { stroke_w * FOCUS_RING_MULT } else { stroke_w };
    let painter = ui.painter();
    painter.rect_filled(rect, radius, track_fill);
    painter.rect_stroke(rect, radius, Stroke::new(border_w, border_color), StrokeKind::Inside);

    let thumb_r = rect.height() * 0.5 - TOGGLE_THUMB_INSET;
    let min_x = rect.left() + TOGGLE_THUMB_INSET + thumb_r;
    let max_x = rect.right() - TOGGLE_THUMB_INSET - thumb_r;
    let thumb_x = egui::lerp(min_x..=max_x, how_on);
    let thumb_color = toggle_thumb_color(theme, checked);
    painter.circle_filled(pos2(thumb_x, rect.center().y), thumb_r, thumb_color);
}

fn toggle_thumb_color(theme: &ThemeBridge, checked: bool) -> Color32 {
    if !checked {
        return theme.palette.text_muted;
    }
    if theme.is_dark {
        theme.palette.background
    } else {
        theme.palette.surface
    }
}

// Yatay orantılı ilerleme veya karşılaştırma çubuğu / Renders a themed horizontal progress bar
pub fn progress_bar(ui: &mut Ui, theme: &ThemeBridge, ratio: f32, fill_color: Color32) {
    let clamped = ratio.clamp(0.0, 1.0);
    let height = theme.config.layout.bar_height;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let radius = CornerRadius::same((height / 2.0) as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, with_alpha(theme.palette.border, BAR_TRACK_ALPHA));
    if clamped > 0.0 {
        let fill_w = (rect.width() * clamped).max(height);
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), height));
        painter.rect_filled(fill_rect, radius, fill_color);
    }
}

// Boş, yükleniyor veya hata durum paneli / Reusable centered state panel for empty/loading/error
pub fn state_panel(
    ui: &mut Ui,
    theme: &ThemeBridge,
    icon: IconId,
    title: &str,
    description: &str,
    accent: Color32,
) {
    let p = &theme.palette;
    let typo = &theme.config.typography;
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(theme.config.spacing.md);
            ui.add(tinted_icon(icon, theme.config.layout.icon_lg, accent));
            ui.add_space(theme.config.spacing.sm);
            ui.label(RichText::new(title).size(typo.heading_md).color(p.text_primary).strong());
            ui.label(RichText::new(description).size(typo.body).color(p.text_muted));
            ui.add_space(theme.config.spacing.md);
        });
    });
}

use egui::{pos2, Color32, CornerRadius, Label, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType};

use crate::ui::theme_bridge::ThemeBridge;

const TOGGLE_TRACK_WIDTH: f32 = 36.0;
const TOGGLE_TRACK_HEIGHT: f32 = 20.0;
const TOGGLE_THUMB_INSET: f32 = 3.0;
const FOCUS_RING_MULT: f32 = 2.0;

// Erişilebilir aç/kapa anahtarı çizer / Renders WCAG-AA keyboard-accessible toggle switch
pub fn toggle_switch(ui: &mut Ui, theme: &ThemeBridge, checked: bool, label: &str) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
        let size = Vec2::new(TOGGLE_TRACK_WIDTH, TOGGLE_TRACK_HEIGHT);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| {
            WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), checked, label)
        });
        if ui.is_rect_visible(rect) {
            paint_toggle_track(ui, theme, rect, &resp, checked);
        }
        if label.is_empty() {
            return resp;
        }
        let text_color = if checked {
            theme.palette.text_primary
        } else {
            theme.palette.text_muted
        };
        let lbl_resp = ui.add(
            Label::new(
                RichText::new(label)
                    .size(theme.config.typography.caption)
                    .color(text_color)
                    .strong(),
            )
            .sense(Sense::click()),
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
    let track_fill = toggle_track_color(theme, checked);
    let border_color = if checked || resp.hovered() || resp.has_focus() {
        p.primary
    } else {
        p.border
    };
    let border_w = if resp.has_focus() { stroke_w * FOCUS_RING_MULT } else { stroke_w };
    let painter = ui.painter();
    painter.rect_filled(rect, radius, track_fill);
    painter.rect_stroke(rect, radius, Stroke::new(border_w, border_color), StrokeKind::Inside);

    let thumb_r = rect.height() * 0.5 - TOGGLE_THUMB_INSET;
    let min_x = rect.left() + TOGGLE_THUMB_INSET + thumb_r;
    let max_x = rect.right() - TOGGLE_THUMB_INSET - thumb_r;
    let thumb_x = egui::lerp(min_x..=max_x, how_on);
    painter.circle_filled(pos2(thumb_x, rect.center().y), thumb_r, toggle_thumb_color(theme, checked));
}

// Anahtar yol rengini döndürür (WCAG kontrast doğrulaması için açık) / Returns toggle track fill
pub fn toggle_track_color(theme: &ThemeBridge, checked: bool) -> Color32 {
    if checked {
        theme.palette.primary
    } else {
        theme.palette.surface
    }
}

// Anahtar düğme rengini döndürür (WCAG kontrast doğrulaması için açık) / Returns toggle thumb fill
pub fn toggle_thumb_color(theme: &ThemeBridge, checked: bool) -> Color32 {
    if !checked {
        return theme.palette.text_muted;
    }
    if theme.is_dark {
        theme.palette.background
    } else {
        theme.palette.surface
    }
}

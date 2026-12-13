use egui::{
    vec2, Button, Color32, CornerRadius, Direction, Frame, Margin, Rect, Response, RichText, Sense,
    Stroke, Ui, Vec2, WidgetInfo, WidgetType,
};

use crate::ui::icons::{tinted_icon, tinted_icon_with_alt, IconId};
use crate::ui::theme_bridge::{
    blend_over, with_alpha, ThemeBridge, DANGER_HOVER_BG_ALPHA, SELECTED_BG_ALPHA,
    SELECTED_BORDER_ALPHA,
};
pub use crate::ui::toggle_widget::{toggle_switch, toggle_thumb_color, toggle_track_color};

const BAR_TRACK_ALPHA: u8 = 45;
const SEGMENT_HEIGHT: f32 = 28.0;
const SEGMENT_CONTAINER_PAD: i8 = 3;
const SEGMENT_GAP: f32 = 3.0;

// Eşit genişlikli segment seçici çizer; tıklanan indeksi döndürür / Equal-width segmented control
pub fn segmented_bar(
    ui: &mut Ui,
    theme: &ThemeBridge,
    labels: &[&str],
    active_idx: usize,
) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }
    let mut clicked = None;
    let frame = Frame::new()
        .fill(theme.palette.surface)
        .stroke(Stroke::new(theme.config.layout.stroke_width, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.config.radii.md as u8))
        .inner_margin(Margin::same(SEGMENT_CONTAINER_PAD));
    frame.show(ui, |ui| {
        let count = labels.len() as f32;
        let seg_w = ((ui.available_width() - SEGMENT_GAP * (count - 1.0)) / count).max(1.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SEGMENT_GAP;
            for (idx, &label) in labels.iter().enumerate() {
                if render_segment_button(ui, theme, label, idx == active_idx, seg_w).clicked() {
                    clicked = Some(idx);
                }
            }
        });
    });
    clicked
}

fn render_segment_button(
    ui: &mut Ui,
    theme: &ThemeBridge,
    label: &str,
    selected: bool,
    width: f32,
) -> Response {
    let p = &theme.palette;
    let (fill, stroke, text_color) = if selected {
        let bg = blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface);
        let border = Stroke::new(
            theme.config.layout.stroke_width,
            with_alpha(p.primary, SELECTED_BORDER_ALPHA),
        );
        (bg, border, p.text_primary)
    } else {
        (Color32::TRANSPARENT, Stroke::NONE, p.text_muted)
    };
    let mut text = RichText::new(label)
        .size(theme.config.typography.caption)
        .color(text_color);
    if selected {
        text = text.strong();
    }
    let btn = Button::new(text)
        .min_size(vec2(width, SEGMENT_HEIGHT))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8))
        .truncate();
    let resp = ui.add(btn);
    resp.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), selected, label)
    });
    resp
}

// Üst çubuk için kompakt 28x28 tek renkli ikon düğmesi / Compact 28x28 header icon button
pub fn header_icon_button(
    ui: &mut Ui,
    theme: &ThemeBridge,
    icon: IconId,
    tooltip: &str,
    active: bool,
    is_danger: bool,
) -> Response {
    let layout = &theme.config.layout;
    let p = &theme.palette;
    let tint = if is_danger { p.danger } else if active { p.primary } else { p.text_primary };
    let fill = if active {
        blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface)
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if active {
        Stroke::new(layout.stroke_width, with_alpha(p.primary, SELECTED_BORDER_ALPHA))
    } else {
        Stroke::NONE
    };
    let img = tinted_icon_with_alt(icon, layout.icon_sm, tint, tooltip);
    let btn = Button::image(img)
        .min_size(Vec2::splat(layout.flyout_icon_btn_size))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8));
    ui.scope(|ui| {
        if is_danger {
            apply_danger_hover_visuals(ui, theme);
        }
        ui.add(btn).on_hover_text(tooltip)
    })
    .inner
}

// Tehlike eylem düğmesi üzerine gelme rengini uygular / Applies danger hover styling in scope
pub fn apply_danger_hover_visuals(ui: &mut Ui, theme: &ThemeBridge) {
    let p = &theme.palette;
    let hover_bg = with_alpha(p.danger, DANGER_HOVER_BG_ALPHA);
    let hover_stroke = Stroke::new(theme.config.layout.stroke_width, p.danger);
    ui.visuals_mut().widgets.hovered.bg_fill = hover_bg;
    ui.visuals_mut().widgets.hovered.bg_stroke = hover_stroke;
    ui.visuals_mut().widgets.active.bg_fill = hover_bg;
    ui.visuals_mut().widgets.active.bg_stroke = hover_stroke;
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
            ui.add_space(theme.config.spacing.sm);
            ui.add(tinted_icon(icon, theme.config.layout.icon_lg, accent));
            ui.add_space(theme.config.spacing.xs);
            ui.label(RichText::new(title).size(typo.heading_md).color(p.text_primary).strong());
            ui.label(RichText::new(description).size(typo.caption).color(p.text_muted));
            ui.add_space(theme.config.spacing.sm);
        });
    });
}

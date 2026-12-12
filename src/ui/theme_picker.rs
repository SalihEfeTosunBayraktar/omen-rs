use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, WidgetType,
};

use crate::config::ThemeConfig;
use crate::ui::color_utils::{blend_over, parse_hex_color, with_alpha};
use crate::ui::sidebar::SELECTED_BG_ALPHA;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;

const SWATCH_RADIUS: f32 = 5.5;
const SWATCH_GAP: f32 = 4.0;
const SWATCH_COUNT: f32 = 3.0;
const CHIP_PAD_X: f32 = 12.0;
const CHIP_PAD_Y: f32 = 8.0;
const CHIP_INNER_GAP: f32 = 8.0;
const SELECTED_STROKE_WIDTH: f32 = 2.0;
const FOCUS_RING_EXPAND: f32 = 2.0;
const HOVER_TINT_ALPHA: u8 = 18;
const SWATCH_STROKE_WIDTH: f32 = 1.0;

// Ayarlar görünümünde 5 tema için canlı renk önizlemeli seçici kartlar / 5-theme swatch card picker
pub fn render_theme_picker(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let active_id = theme.config.resolve_name(&state.draft_settings.theme);
    ui.label(
        egui::RichText::new(format!("{}:", state.text("settings.theme")))
            .color(theme.palette.text_primary)
            .strong(),
    );
    ui.add_space(theme.config.spacing.xs);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(theme.config.spacing.sm, theme.config.spacing.sm);
        for theme_id in &theme.config.theme_order {
            let selected = active_id == theme_id;
            if render_theme_chip(ui, state, theme, theme_id, selected) {
                actions.push(UiAction::SetTheme(theme_id.clone()));
            }
        }
    });
}

fn render_theme_chip(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    theme_id: &str,
    selected: bool,
) -> bool {
    let key = ThemeConfig::theme_i18n_key(theme_id);
    let label = state.text(&key);
    let preview = theme.config.palette_for(theme_id);
    let font_id = FontId::proportional(theme.config.typography.body);
    let text_galley = ui.painter().layout_no_wrap(label.to_string(), font_id, Color32::WHITE);
    let swatches_w = SWATCH_COUNT * (SWATCH_RADIUS * 2.0) + (SWATCH_COUNT - 1.0) * SWATCH_GAP;
    let total_w = CHIP_PAD_X * 2.0 + swatches_w + CHIP_INNER_GAP + text_galley.size().x;
    let total_h = (text_galley.size().y.max(SWATCH_RADIUS * 2.0)) + CHIP_PAD_Y * 2.0;

    let (rect, response) = ui.allocate_exact_size(vec2(total_w, total_h), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), selected, label)
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    paint_theme_chip(ui, rect, &response, theme, preview, label, selected);
    response.clicked()
}

fn paint_theme_chip(
    ui: &Ui,
    rect: egui::Rect,
    response: &egui::Response,
    theme: &ThemeBridge,
    preview: &crate::config::ThemePalette,
    label: &str,
    selected: bool,
) {
    let painter = ui.painter();
    let p = &theme.palette;
    let radius = CornerRadius::same(theme.config.radii.md as u8);
    let fill = chip_fill(p, selected, response.hovered());
    let stroke = chip_stroke(theme, selected, response.hovered());
    painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);

    if response.has_focus() {
        let focus_stroke = Stroke::new(SELECTED_STROKE_WIDTH, p.primary);
        painter.rect_stroke(
            rect.expand(FOCUS_RING_EXPAND),
            radius,
            focus_stroke,
            StrokeKind::Outside,
        );
    }

    let text_x = paint_swatches(painter, rect, preview);
    let text_color = if selected { p.primary } else { p.text_primary };
    let font_id = FontId::proportional(theme.config.typography.body);
    painter.text(
        pos2(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font_id,
        text_color,
    );
}

fn paint_swatches(
    painter: &egui::Painter,
    rect: egui::Rect,
    preview: &crate::config::ThemePalette,
) -> f32 {
    let swatches = [
        parse_hex_color(&preview.background),
        parse_hex_color(&preview.card),
        parse_hex_color(&preview.primary),
    ];
    let swatch_border = Stroke::new(SWATCH_STROKE_WIDTH, parse_hex_color(&preview.border));
    let mut cx = rect.left() + CHIP_PAD_X + SWATCH_RADIUS;
    let cy = rect.center().y;
    for color in swatches {
        painter.circle(pos2(cx, cy), SWATCH_RADIUS, color, swatch_border);
        cx += SWATCH_RADIUS * 2.0 + SWATCH_GAP;
    }
    cx - SWATCH_RADIUS - SWATCH_GAP + CHIP_INNER_GAP
}

fn chip_fill(
    p: &crate::ui::theme_bridge::ResolvedPalette,
    selected: bool,
    hovered: bool,
) -> Color32 {
    if selected {
        blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface)
    } else if hovered {
        blend_over(with_alpha(p.primary, HOVER_TINT_ALPHA), p.surface)
    } else {
        p.surface
    }
}

fn chip_stroke(theme: &ThemeBridge, selected: bool, hovered: bool) -> Stroke {
    let p = &theme.palette;
    if selected {
        Stroke::new(SELECTED_STROKE_WIDTH, p.primary)
    } else if hovered {
        Stroke::new(theme.config.layout.stroke_width, p.primary)
    } else {
        Stroke::new(theme.config.layout.stroke_width, p.border)
    }
}

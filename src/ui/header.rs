use egui::{pos2, Align, Button, Frame, Layout, Margin, Rect, RichText, Stroke, TopBottomPanel, Ui, Vec2};

use crate::config::theme_tokens::LayoutTokens;
use crate::config::ThemeConfig;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::window_chrome::{
    handle_titlebar_drag, is_window_maximized, paint_chrome_divider, render_window_controls,
};

const HEADER_ID: &str = "omen_header_bar";

// Pencere genişliğine göre dar başlık düzenine geçilip geçilmeyeceğini belirler / Checks compact header mode
pub fn is_narrow_header(window_width: f32, layout: &LayoutTokens) -> bool {
    window_width < layout.compact_header_breakpoint
}

// Ekran görüntüsü modunda kişisel bilgisayar adını gizler / Hides personal hostname in screenshot mode
pub fn header_device_label<'a>(
    hostname: Option<&'a str>,
    target_model: &'a str,
    screenshot_mode: bool,
) -> &'a str {
    if screenshot_mode {
        return target_model;
    }
    hostname
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .unwrap_or(target_model)
}

// Tek birleşik çerçevesiz üst başlık çubuğunu çizer / Renders unified frameless titlebar and controls
pub fn render_header(
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let width = ctx.screen_rect().width();
    let narrow = is_narrow_header(width, &theme.config.layout);
    let pad_x = if narrow { theme.config.spacing.sm } else { theme.config.spacing.md } as i8;
    let frame = Frame::new()
        .fill(theme.palette.surface)
        .inner_margin(Margin::symmetric(pad_x, 0));

    let panel_resp = TopBottomPanel::top(HEADER_ID)
        .exact_height(theme.config.layout.header_height)
        .frame(frame)
        .show(ctx, |ui| {
            let controls_left = ui
                .horizontal_centered(|ui| {
                    render_brand(ui, state, theme, narrow);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        render_controls(ui, ctx, state, theme, actions);
                        ui.min_rect().left()
                    })
                    .inner
                })
                .inner;
            let drag_rect = compute_drag_rect(ctx, ui.max_rect(), controls_left, theme);
            handle_titlebar_drag(ui, ctx, drag_rect);
        });
    paint_header_bottom_rule(ctx, panel_resp.response.layer_id, panel_resp.response.rect, theme);
}

fn compute_drag_rect(
    ctx: &egui::Context,
    bar_rect: Rect,
    controls_left: f32,
    theme: &ThemeBridge,
) -> Rect {
    let top_guard = if is_window_maximized(ctx) {
        0.0
    } else {
        theme.config.layout.top_resize_border_px
    };
    Rect::from_min_max(
        pos2(bar_rect.min.x, bar_rect.min.y + top_guard),
        pos2(controls_left.min(bar_rect.max.x), bar_rect.max.y),
    )
}

fn paint_header_bottom_rule(
    ctx: &egui::Context,
    layer_id: egui::LayerId,
    rect: Rect,
    theme: &ThemeBridge,
) {
    let painter = ctx.layer_painter(layer_id);
    let y = rect.max.y - theme.config.layout.stroke_width * 0.5;
    painter.line_segment(
        [pos2(rect.min.x, y), pos2(rect.max.x, y)],
        Stroke::new(theme.config.layout.stroke_width, theme.palette.border),
    );
}

fn render_brand(ui: &mut Ui, state: &UiState, theme: &ThemeBridge, narrow: bool) {
    let p = &theme.palette;
    let typo = &theme.config.typography;
    let logo_sz = if narrow { theme.config.layout.icon_md } else { theme.config.layout.icon_lg };
    ui.add(tinted_icon(IconId::Logo, logo_sz, p.primary));
    if narrow {
        ui.label(
            RichText::new(state.text("app.title"))
                .size(typo.body)
                .color(p.text_primary)
                .strong(),
        );
        return;
    }
    let text_h = typo.heading_md + typo.caption + theme.config.spacing.xs;
    let top_pad = ((theme.config.layout.header_height - text_h) * 0.5).max(0.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(top_pad);
        ui.label(
            RichText::new(state.text("app.title"))
                .size(typo.heading_md)
                .color(p.text_primary)
                .strong(),
        );
        let hostname = state.snapshot.as_ref().map(|s| s.telemetry.hostname.as_str());
        let device = header_device_label(
            hostname,
            &state.bundle.app.app.target_model,
            state.screenshot_mode,
        );
        let subtitle = format!("{device} · {}", state.bundle.app.app.target_board);
        ui.label(RichText::new(subtitle).size(typo.caption).color(p.text_muted));
    });
}

fn render_controls(
    ui: &mut Ui,
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let p = &theme.palette;
    let icon_sz = theme.config.layout.icon_sm;
    let btn_sz = Vec2::splat(theme.config.layout.win_ctrl_height);

    render_window_controls(ui, ctx, state, theme);
    paint_chrome_divider(ui, theme);

    let theme_icon = if state.is_dark() { IconId::Sun } else { IconId::Moon };
    let theme_key = ThemeConfig::theme_i18n_key(state.active_theme_id());
    let theme_tooltip = format!("{} · {}", state.text(&theme_key), state.text("a11y.theme_toggle"));
    if ui
        .add(Button::image(tinted_icon(theme_icon, icon_sz, p.primary)).min_size(btn_sz))
        .on_hover_text(theme_tooltip)
        .clicked()
    {
        actions.push(UiAction::ToggleTheme);
    }
}

use egui::{Align, Button, CornerRadius, Frame, Layout, Margin, RichText, Stroke, TopBottomPanel, Ui};

pub use crate::ui::flyout_footer::next_backlight_state;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{NavTab, UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::widgets::{apply_danger_hover_visuals, header_icon_button};

const HEADER_PANEL_ID: &str = "omen_flyout_header";
const EXIT_BTN_HEIGHT: f32 = 26.0;

// 38px açılır pencere üst başlığını çizer (Ana görünüm ve Ayarlar için) / Renders 38px flyout header
pub fn render_flyout_header(
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let height = theme.config.layout.flyout_header_height;
    let pad_x = theme.config.spacing.md as i8;
    let frame = Frame::new()
        .fill(theme.palette.surface)
        .inner_margin(Margin::symmetric(pad_x, 0));
    TopBottomPanel::top(HEADER_PANEL_ID)
        .exact_height(height)
        .frame(frame)
        .show(ctx, |ui| {
            match state.active_tab {
                NavTab::Main => render_main_header_row(ui, state, theme, actions),
                NavTab::Settings => render_settings_header_row(ui, state, theme, actions),
            }
            paint_bottom_hairline(ui, theme);
        });
}

fn render_main_header_row(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal_centered(|ui| {
        ui.add(tinted_icon(IconId::Logo, theme.config.layout.icon_md, theme.palette.text_primary));
        ui.add_space(theme.config.spacing.xs);
        ui.label(
            RichText::new(&state.bundle.app.app.name)
                .size(theme.config.typography.heading_md)
                .color(theme.palette.text_primary)
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
            let settings_tip = state.text("a11y.settings_button");
            if header_icon_button(ui, theme, IconId::Settings, settings_tip, false, false).clicked()
            {
                actions.push(UiAction::SelectTab(NavTab::Settings));
            }
            let theme_icon = if state.is_dark() { IconId::Sun } else { IconId::Moon };
            let theme_tip = state.text("a11y.theme_toggle");
            if header_icon_button(ui, theme, theme_icon, theme_tip, false, false).clicked() {
                actions.push(UiAction::ToggleTheme);
            }
        });
    });
}

fn render_settings_header_row(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal_centered(|ui| {
        let back_tip = state.text("a11y.back_button");
        if header_icon_button(ui, theme, IconId::ArrowLeft, back_tip, false, false).clicked() {
            actions.push(UiAction::SelectTab(NavTab::Main));
        }
        ui.add_space(theme.config.spacing.xs);
        ui.label(
            RichText::new(state.text("settings.title"))
                .size(theme.config.typography.heading_md)
                .color(theme.palette.text_primary)
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            render_exit_button(ui, state, theme, actions);
        });
    });
}

fn render_exit_button(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let p = &theme.palette;
    let label = state.text("tray.menu_exit");
    let tip = state.text("a11y.exit_button");
    let img = tinted_icon(IconId::Power, theme.config.layout.icon_sm, p.danger);
    let text = RichText::new(label)
        .size(theme.config.typography.caption)
        .color(p.danger)
        .strong();
    let btn = Button::image_and_text(img, text)
        .min_size(egui::vec2(0.0, EXIT_BTN_HEIGHT))
        .fill(egui::Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8));
    let clicked = ui
        .scope(|ui| {
            apply_danger_hover_visuals(ui, theme);
            ui.add(btn).on_hover_text(tip).clicked()
        })
        .inner;
    if clicked {
        actions.push(UiAction::ExitApp);
    }
}

fn paint_bottom_hairline(ui: &Ui, theme: &ThemeBridge) {
    let rect = ui.max_rect();
    let y = rect.bottom() - theme.config.layout.stroke_width * 0.5;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        Stroke::new(theme.config.layout.stroke_width, theme.palette.border),
    );
}

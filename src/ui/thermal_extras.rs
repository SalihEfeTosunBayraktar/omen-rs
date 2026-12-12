use egui::{RichText, Ui};

use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::widgets::toggle_switch;

// Klavye arka ışığı anahtarının bir sonraki hedef durumunu hesaplar / Computes next backlight state
pub fn next_backlight_state(current: Option<bool>) -> bool {
    !matches!(current, Some(true))
}

// Klavye arka ışığı kontrol kartını çizer / Renders compact keyboard backlight toggle card
pub fn render_backlight_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let current =
        state.snapshot.as_ref().and_then(|s| s.hardware.as_ref()).and_then(|h| h.backlight_on);
    let is_on = current == Some(true);
    let status_label = backlight_label(state, current);

    theme.card_frame().show(ui, |ui| {
        ui.set_min_height(theme.config.layout.compact_card_min_height);
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Keyboard, theme.config.layout.icon_md, theme.palette.primary));
            ui.label(
                RichText::new(state.text("thermal.backlight_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.sm);
        ui.add_enabled_ui(writable, |ui| {
            if toggle_switch(ui, theme, is_on, status_label).clicked() {
                actions.push(UiAction::SetBacklight(next_backlight_state(current)));
            }
        });
    });
}

fn backlight_label(state: &UiState, current: Option<bool>) -> &str {
    match current {
        Some(true) => state.text("thermal.backlight_on"),
        Some(false) => state.text("thermal.backlight_off"),
        None => state.text("probe.not_available"),
    }
}

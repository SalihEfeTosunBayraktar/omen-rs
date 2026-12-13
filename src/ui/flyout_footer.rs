use egui::{Align, Button, Frame, Label, Layout, Margin, RichText, Stroke, TopBottomPanel, Ui};

use crate::model::telemetry::PowerSource;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::widgets::toggle_switch;

const MAIN_FOOTER_ID: &str = "omen_flyout_footer";
const SETTINGS_FOOTER_ID: &str = "omen_flyout_settings_footer";
const LOW_BATTERY_PCT: u8 = 25;

// Klavye arka ışığı anahtarının bir sonraki hedef durumunu hesaplar / Computes next backlight state
pub fn next_backlight_state(current: Option<bool>) -> bool {
    !matches!(current, Some(true))
}

// Ana açılır pencere alt hızlı işlem şeridini çizer (Klavye ışığı + Pil/AC) / Renders main quick footer
pub fn render_flyout_main_footer(
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    footer_panel(MAIN_FOOTER_ID, theme).show(ctx, |ui| {
        paint_top_hairline(ui, theme);
        ui.horizontal_centered(|ui| {
            render_backlight_quick_toggle(ui, state, theme, writable, actions);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                render_battery_status(ui, state, theme);
            });
        });
    });
}

// Ayarlar alt çubuğu: sürüm · anakart (sol) + Varsayılanlara Sıfırla (sağ) / Compact settings footer
pub fn render_flyout_settings_footer(
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let meta = &state.bundle.app.app;
    let version_info = format!("v{} · {}", meta.version, meta.target_board);
    footer_panel(SETTINGS_FOOTER_ID, theme).show(ctx, |ui| {
        paint_top_hairline(ui, theme);
        ui.horizontal_centered(|ui| {
            ui.label(
                RichText::new(&version_info)
                    .size(theme.config.typography.caption)
                    .monospace()
                    .color(theme.palette.text_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let btn = Button::new(
                    RichText::new(state.text("settings.reset"))
                        .size(theme.config.typography.caption)
                        .color(theme.palette.text_primary),
                );
                if ui.add(btn).clicked() {
                    actions.push(UiAction::ResetSettings);
                }
            });
        });
    });
}

fn footer_panel(id: &'static str, theme: &ThemeBridge) -> TopBottomPanel {
    let height = theme.config.layout.flyout_header_height;
    let pad_x = theme.config.spacing.md as i8;
    let frame = Frame::new()
        .fill(theme.palette.surface)
        .inner_margin(Margin::symmetric(pad_x, 0));
    TopBottomPanel::bottom(id).exact_height(height).frame(frame)
}

fn render_backlight_quick_toggle(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let current = state
        .snapshot
        .as_ref()
        .and_then(|s| s.hardware.as_ref())
        .and_then(|h| h.backlight_on);
    let is_on = current == Some(true);
    let status = match current {
        Some(true) => state.text("thermal.backlight_on"),
        Some(false) => state.text("thermal.backlight_off"),
        None => state.text("probe.not_available"),
    };
    ui.add(tinted_icon(IconId::Keyboard, theme.config.layout.icon_sm, theme.palette.text_muted));
    ui.add(
        Label::new(
            RichText::new(state.text("flyout.backlight"))
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted),
        )
        .truncate(),
    );
    ui.add_enabled_ui(writable, |ui| {
        if toggle_switch(ui, theme, is_on, status).clicked() {
            actions.push(UiAction::SetBacklight(next_backlight_state(current)));
        }
    });
}

fn render_battery_status(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    let Some(snap) = state.snapshot.as_ref() else {
        return;
    };
    let power = &snap.telemetry.power;
    let src_key = match power.source {
        PowerSource::Ac => "flyout.power_ac",
        PowerSource::Battery => "flyout.power_battery",
        PowerSource::Unknown => "probe.power_unknown",
    };
    let is_low_battery = power.source == PowerSource::Battery
        && power.battery_percent.is_some_and(|pct| pct <= LOW_BATTERY_PCT);
    let (icon_color, text_color) = if is_low_battery {
        (theme.palette.warning, theme.palette.warning)
    } else {
        (theme.palette.text_muted, theme.palette.text_primary)
    };
    let pct = power
        .battery_percent
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| state.text("common.unavailable").to_string());
    let text = format!("{pct} · {}", state.text(src_key));
    ui.add(
        Label::new(
            RichText::new(text)
                .size(theme.config.typography.caption)
                .monospace()
                .color(text_color),
        )
        .truncate(),
    );
    ui.add(tinted_icon(IconId::Battery, theme.config.layout.icon_sm, icon_color));
}

fn paint_top_hairline(ui: &Ui, theme: &ThemeBridge) {
    let rect = ui.max_rect();
    let y = rect.top() + theme.config.layout.stroke_width * 0.5;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        Stroke::new(theme.config.layout.stroke_width, theme.palette.border),
    );
}

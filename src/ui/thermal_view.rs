use egui::{Checkbox, Label, RichText, Ui};

use crate::config::theme_tokens::LayoutTokens;
use crate::model::hardware::{FanMode, ThermalProfile};
use crate::ui::curve_editor::render_fan_curve_card;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::thermal_banners::render_thermal_banners;
use crate::ui::thermal_controls::{
    render_fan_control_card, render_fan_mode_bar, render_max_fan_status_card,
};
use crate::ui::thermal_extras::render_backlight_card;
use crate::ui::widgets::{page_heading, state_panel};

const THERMAL_PROFILES: [(ThermalProfile, &str); 4] = [
    (ThermalProfile::Quiet, "thermal.quiet"),
    (ThermalProfile::Balanced, "thermal.balanced"),
    (ThermalProfile::Cool, "thermal.cool"),
    (ThermalProfile::Performance, "thermal.performance"),
];

// Aktif fan moduna göre gösterilecek alt panel / Active fan mode detail panel
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveFanPanel {
    Auto,
    Manual,
    Curve,
    MaxFan,
}

// Seçili fan modundan ilgili panel türünü çözer / Maps active FanMode to its dedicated panel
pub fn active_fan_panel(mode: FanMode) -> ActiveFanPanel {
    match mode {
        FanMode::Auto => ActiveFanPanel::Auto,
        FanMode::Manual { .. } => ActiveFanPanel::Manual,
        FanMode::Curve { .. } => ActiveFanPanel::Curve,
        FanMode::MaxFan => ActiveFanPanel::MaxFan,
    }
}

// Donanım kontrol kartı satırı sütun sayısını hesaplar / Computes 3-card hardware controls row columns
pub fn thermal_controls_row_columns(available_width: f32, layout: &LayoutTokens) -> usize {
    if available_width >= layout.desktop_grid_breakpoint {
        3
    } else {
        1
    }
}

// Fan, termal profil ve klavye ışığı görünümü / Thermal, fan mode, and hardware controls view
pub fn render_thermal(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    page_heading(ui, theme, state.text("thermal.title"));
    if state.snapshot.is_none() {
        state_panel(
            ui,
            theme,
            IconId::Activity,
            state.text("state.loading"),
            state.text("state.loading_hint"),
            theme.palette.primary,
        );
        return;
    }
    render_thermal_banners(ui, state, theme, actions);
    let writable = state.elevated && !state.is_safe_mode();
    render_fan_mode_bar(ui, state, theme, writable, actions);
    render_active_mode_panel(ui, state, theme, writable, actions);
    ui.add_space(theme.config.spacing.md);
    render_hardware_controls_row(ui, state, theme, writable, actions);
}

fn render_active_mode_panel(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    match active_fan_panel(state.active_fan_mode) {
        ActiveFanPanel::Auto => {}
        ActiveFanPanel::Manual => {
            ui.add_space(theme.config.spacing.sm);
            render_fan_control_card(ui, state, theme, writable, actions);
        }
        ActiveFanPanel::Curve => {
            ui.add_space(theme.config.spacing.sm);
            render_fan_curve_card(ui, state, theme, actions);
        }
        ActiveFanPanel::MaxFan => {
            ui.add_space(theme.config.spacing.sm);
            render_max_fan_status_card(ui, state, theme, writable, actions);
        }
    }
}

fn render_hardware_controls_row(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let cols = thermal_controls_row_columns(ui.available_width(), &theme.config.layout);
    let gap = theme.config.spacing.sm;
    ui.columns(cols, |columns| {
        render_safe_mode_card(&mut columns[0], state, theme, actions);
        if cols == 1 {
            columns[0].add_space(gap);
        }
        render_profile_card(&mut columns[1 % cols], state, theme, writable, actions);
        if cols == 1 {
            columns[0].add_space(gap);
        }
        render_backlight_card(&mut columns[2 % cols], state, theme, writable, actions);
    });
}

fn render_safe_mode_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let locked = state.is_safe_mode();
    let (icon, accent, status_key) = safe_mode_visuals(theme, locked);
    theme.card_frame().show(ui, |ui| {
        ui.set_min_height(theme.config.layout.compact_card_min_height);
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(icon, theme.config.layout.icon_md, accent));
            ui.label(
                RichText::new(state.text("thermal.safe_mode_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.xs);
        render_safe_mode_checkbox(ui, state, locked, actions);
        ui.add(
            Label::new(
                RichText::new(state.text(status_key))
                    .size(theme.config.typography.caption)
                    .color(accent),
            )
            .truncate(),
        );
    });
}

fn safe_mode_visuals(theme: &ThemeBridge, locked: bool) -> (IconId, egui::Color32, &'static str) {
    if locked {
        (IconId::Lock, theme.palette.warning, "safe_mode.locked")
    } else {
        (IconId::Unlock, theme.palette.success, "safe_mode.unlocked")
    }
}

fn render_safe_mode_checkbox(
    ui: &mut Ui,
    state: &UiState,
    locked: bool,
    actions: &mut Vec<UiAction>,
) {
    // Yönetici yetkisi yoksa kilit açma yanıltmamak için pasif tutulur / Disabled when non-admin
    let mut next = locked;
    if ui
        .add_enabled(
            state.elevated,
            Checkbox::new(&mut next, state.text("thermal.safe_mode_toggle")),
        )
        .on_hover_text(state.text("a11y.safe_mode_toggle"))
        .changed()
    {
        actions.push(UiAction::SetSafeMode(next));
    }
}

fn render_profile_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    theme.card_frame().show(ui, |ui| {
        ui.set_min_height(theme.config.layout.compact_card_min_height);
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Thermometer, theme.config.layout.icon_md, theme.palette.primary));
            ui.label(
                RichText::new(state.text("thermal.profile_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.sm);
        ui.add_enabled_ui(writable, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (profile, key) in THERMAL_PROFILES {
                    if ui.selectable_label(state.selected_profile == profile, state.text(key)).clicked() {
                        actions.push(UiAction::ApplyThermalProfile(profile));
                    }
                }
            });
        });
    });
}

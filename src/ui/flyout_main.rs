use egui::{Align, Button, Layout, RichText, Ui, Vec2};

use crate::model::hardware::{FanMode, ThermalProfile};
use crate::ui::flyout_curve::render_curve_panel;
use crate::ui::flyout_manual::render_manual_panel;
use crate::ui::flyout_telemetry::render_telemetry_strip;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::thermal_banners::render_thermal_banners;
use crate::ui::widgets::{segmented_bar, state_panel};

const THERMAL_PROFILES: [ThermalProfile; 4] = [
    ThermalProfile::Quiet,
    ThermalProfile::Balanced,
    ThermalProfile::Cool,
    ThermalProfile::Performance,
];
const MAX_FAN_BTN_HEIGHT: f32 = 30.0;

// Aktif fan moduna göre gösterilecek bağlamsal alt panel / Active contextual fan panel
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

// Ana kompakt tepsi açılır penceresi içeriğini çizer / Renders compact main tray flyout view
pub fn render_flyout_main(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let Some(snapshot) = state.snapshot.clone() else {
        state_panel(
            ui,
            theme,
            IconId::Activity,
            state.text("state.loading"),
            state.text("state.loading_hint"),
            theme.palette.primary,
        );
        return;
    };
    render_telemetry_strip(ui, state, theme, &snapshot);
    ui.add_space(theme.config.spacing.sm);
    render_thermal_banners(ui, state, theme, actions);
    render_fan_mode_segmented(ui, state, theme, writable, actions);
    ui.add_space(theme.config.spacing.sm);
    render_active_mode_section(ui, state, theme, writable, actions);
}

fn render_fan_mode_segmented(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let labels = [
        state.text("flyout.mode_auto"),
        state.text("flyout.mode_manual"),
        state.text("flyout.mode_curve"),
        state.text("flyout.mode_max"),
    ];
    let active_idx = match active_fan_panel(state.active_fan_mode) {
        ActiveFanPanel::Auto => 0,
        ActiveFanPanel::Manual => 1,
        ActiveFanPanel::Curve => 2,
        ActiveFanPanel::MaxFan => 3,
    };
    let clicked = ui
        .add_enabled_ui(writable, |ui| segmented_bar(ui, theme, &labels, active_idx))
        .inner;
    if let Some(idx) = clicked {
        if idx != active_idx {
            let action = match idx {
                0 => UiAction::ApplyFanAuto,
                1 => UiAction::ApplyFanManual {
                    cpu_level: state.manual_cpu_level,
                    gpu_level: state.manual_gpu_level,
                },
                2 => UiAction::ApplyFanCurve,
                _ => UiAction::SetMaxFan(true),
            };
            actions.push(action);
        }
    }
}

fn render_active_mode_section(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    match active_fan_panel(state.active_fan_mode) {
        ActiveFanPanel::Auto => render_auto_profile_card(ui, state, theme, writable, actions),
        ActiveFanPanel::Manual => render_manual_panel(ui, state, theme, writable, actions),
        ActiveFanPanel::Curve => render_curve_panel(ui, state, theme, actions),
        ActiveFanPanel::MaxFan => render_max_fan_card(ui, state, theme, writable, actions),
    }
}

fn render_auto_profile_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let labels = [
        state.text("thermal.quiet"),
        state.text("thermal.balanced"),
        state.text("thermal.cool"),
        state.text("thermal.performance"),
    ];
    let active_idx = THERMAL_PROFILES
        .iter()
        .position(|&p| p == state.selected_profile)
        .unwrap_or(1);
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(state.text("thermal.profile_card"))
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted)
                .strong(),
        );
        ui.add_space(theme.config.spacing.sm);
        let clicked = ui
            .add_enabled_ui(writable, |ui| segmented_bar(ui, theme, &labels, active_idx))
            .inner;
        if let Some(idx) = clicked {
            actions.push(UiAction::ApplyThermalProfile(THERMAL_PROFILES[idx]));
        }
    });
}

fn render_max_fan_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let rpm_text = format_max_fan_rpms(state);
    let p = &theme.palette;
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Fan, theme.config.layout.icon_sm, p.warning));
            ui.label(RichText::new(state.text("fan.mode_max")).size(theme.config.typography.body).color(p.text_primary).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&rpm_text).size(theme.config.typography.caption).monospace().color(p.warning).strong());
            });
        });
        ui.add_space(theme.config.spacing.sm);
        ui.add_enabled_ui(writable, |ui| {
            let btn = Button::new(RichText::new(state.text("thermal.fan_reset_auto")).color(p.text_primary).strong())
                .min_size(Vec2::new(ui.available_width(), MAX_FAN_BTN_HEIGHT));
            if ui.add(btn).clicked() {
                actions.push(UiAction::ApplyFanAuto);
            }
        });
    });
}

fn format_max_fan_rpms(state: &UiState) -> String {
    let hw = state.snapshot.as_ref().and_then(|s| s.hardware.as_ref());
    let na = state.text("common.unavailable");
    let cpu = hw.and_then(|h| h.cpu_fan_rpm).map_or_else(|| na.to_string(), |r| r.to_string());
    let gpu = hw.and_then(|h| h.gpu_fan_rpm).map_or_else(|| na.to_string(), |r| r.to_string());
    format!("CPU {cpu} · GPU {gpu} RPM")
}

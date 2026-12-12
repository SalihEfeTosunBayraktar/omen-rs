use egui::{RichText, Slider, Ui};

use crate::model::hardware::FanMode;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;

// 4 modlu temiz fan kontrol seçici şeridi / Clean 4-mode fan control selector bar
pub fn render_fan_mode_bar(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let mode = state.active_fan_mode;
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Fan, theme.config.layout.icon_md, theme.palette.chart_fan));
            ui.label(
                RichText::new(state.text("thermal.fan_mode_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.xs);
        ui.horizontal_wrapped(|ui| {
            render_mode_buttons(ui, state, mode, writable, actions);
        });
    });
}

fn render_mode_buttons(
    ui: &mut Ui,
    state: &UiState,
    mode: FanMode,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let is_auto = mode == FanMode::Auto;
    let is_manual = matches!(mode, FanMode::Manual { .. });
    let is_curve = matches!(mode, FanMode::Curve { .. });
    let is_max = mode == FanMode::MaxFan;
    ui.add_enabled_ui(writable, |ui| {
        if ui.selectable_label(is_auto, state.text("fan.mode_auto")).clicked() && !is_auto {
            actions.push(UiAction::ApplyFanAuto);
        }
        if ui.selectable_label(is_manual, state.text("fan.mode_manual")).clicked() && !is_manual {
            actions.push(UiAction::ApplyFanManual {
                cpu_level: state.manual_cpu_level,
                gpu_level: state.manual_gpu_level,
            });
        }
        if ui.selectable_label(is_curve, state.text("fan.mode_curve")).clicked() && !is_curve {
            actions.push(UiAction::ApplyFanCurve);
        }
        if ui.selectable_label(is_max, state.text("fan.mode_max")).clicked() && !is_max {
            actions.push(UiAction::SetMaxFan(true));
        }
    });
}

// Manuel sabit fan hızı sürgü ve uygulama kartı / Manual fixed fan speed sliders and apply card
pub fn render_fan_control_card(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let bounds = state.fan_bounds();
    let rpm_mult = state.bundle.app.wmi.rpm_multiplier;
    let title = state.text("fan.mode_manual").to_string();
    let apply_lbl = state.text("thermal.fan_apply").to_string();

    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Fan, theme.config.layout.icon_md, theme.palette.chart_fan));
            ui.label(RichText::new(title).size(theme.config.typography.heading_md).strong());
        });
        ui.add_space(theme.config.spacing.sm);
        ui.add_enabled_ui(writable, |ui| {
            render_fan_sliders(ui, state, bounds, rpm_mult);
            ui.add_space(theme.config.spacing.sm);
            if ui.button(apply_lbl).clicked() {
                actions.push(UiAction::ApplyFanManual {
                    cpu_level: state.manual_cpu_level,
                    gpu_level: state.manual_gpu_level,
                });
            }
        });
    });
}

// Maksimum fan canlı devir durumu ve güvenli BIOS Otomatik devir kartı / Max Fan live status card
pub fn render_max_fan_status_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Fan, theme.config.layout.icon_md, theme.palette.warning));
            ui.label(
                RichText::new(state.text("fan.mode_max"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.xs);
        render_max_fan_rpm_row(ui, state, theme);
        ui.add_space(theme.config.spacing.sm);
        ui.add_enabled_ui(writable, |ui| {
            if ui.button(state.text("thermal.fan_reset_auto")).clicked() {
                actions.push(UiAction::ApplyFanAuto);
            }
        });
    });
}

fn render_max_fan_rpm_row(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    let hw = state.snapshot.as_ref().and_then(|s| s.hardware.as_ref());
    let na = state.text("probe.not_available");
    let cpu_rpm = format_rpm(hw.and_then(|h| h.cpu_fan_rpm), na);
    let gpu_rpm = format_rpm(hw.and_then(|h| h.gpu_fan_rpm), na);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{}: {cpu_rpm}", state.text("probe.fan_cpu_rpm")))
                .monospace()
                .strong(),
        );
        ui.add_space(theme.config.spacing.md);
        ui.label(
            RichText::new(format!("{}: {gpu_rpm}", state.text("probe.fan_gpu_rpm")))
                .monospace()
                .strong(),
        );
    });
}

fn render_fan_sliders(ui: &mut Ui, state: &mut UiState, bounds: (u8, u8), rpm_mult: u32) {
    let cpu_lbl = state.text("thermal.fan_level_cpu").to_string();
    let gpu_lbl = state.text("thermal.fan_level_gpu").to_string();
    let cpu_rpm = u32::from(state.manual_cpu_level) * rpm_mult;
    let gpu_rpm = u32::from(state.manual_gpu_level) * rpm_mult;
    ui.horizontal(|ui| {
        ui.label(format!("{cpu_lbl}:"));
        ui.add(Slider::new(&mut state.manual_cpu_level, bounds.0..=bounds.1));
        ui.label(RichText::new(format!("~{cpu_rpm} RPM")).monospace());
    });
    ui.horizontal(|ui| {
        ui.label(format!("{gpu_lbl}:"));
        ui.add(Slider::new(&mut state.manual_gpu_level, bounds.0..=bounds.1));
        ui.label(RichText::new(format!("~{gpu_rpm} RPM")).monospace());
    });
}

fn format_rpm(rpm: Option<u32>, fallback: &str) -> String {
    rpm.map(|r| format!("{r} RPM"))
        .unwrap_or_else(|| fallback.to_string())
}

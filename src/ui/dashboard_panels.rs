use egui::{RichText, Ui};

use crate::model::hardware::FanMode;
use crate::model::telemetry::MonitorSnapshot;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::UiState;
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::widgets::{sparkline_chart, status_pill, ChartSeries};

const TEMP_CHART_MIN: f32 = 20.0;
const TEMP_CHART_MAX: f32 = 105.0;
const UTIL_CHART_MIN: f32 = 0.0;
const UTIL_CHART_MAX: f32 = 100.0;

// Canlı sıcaklık ve kullanım grafiklerini çizer / Renders temperature and utilization sparkline charts
pub fn render_charts_grid(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    let cols = if ui.available_width() >= theme.config.layout.wide_breakpoint {
        2
    } else {
        1
    };
    ui.columns(cols, |columns| {
        render_temp_chart(&mut columns[0], state, theme);
        if cols == 1 {
            columns[0].add_space(theme.config.spacing.sm);
        }
        render_util_chart(&mut columns[1 % cols], state, theme);
    });
}

fn render_temp_chart(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    let cpu: Vec<f32> = state.history.iter().filter_map(|s| s.cpu_temp_celsius).collect();
    let gpu: Vec<f32> = state.history.iter().filter_map(|s| s.gpu_temp_celsius).collect();
    let series = [
        ChartSeries {
            label: state.text("dashboard.cpu_series"),
            color: theme.palette.chart_cpu,
            values: &cpu,
            unit: "°C",
        },
        ChartSeries {
            label: state.text("dashboard.gpu_series"),
            color: theme.palette.chart_gpu,
            values: &gpu,
            unit: "°C",
        },
    ];
    sparkline_chart(
        ui,
        theme,
        state.text("dashboard.temp_chart"),
        state.text("dashboard.chart_waiting"),
        (TEMP_CHART_MIN, TEMP_CHART_MAX),
        &series,
    );
}

fn render_util_chart(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    let cpu: Vec<f32> = state.history.iter().map(|s| s.cpu_usage_percent).collect();
    let gpu: Vec<f32> = state.history.iter().filter_map(|s| s.gpu_util_percent).collect();
    let series = [
        ChartSeries {
            label: state.text("dashboard.cpu_series"),
            color: theme.palette.chart_cpu,
            values: &cpu,
            unit: "%",
        },
        ChartSeries {
            label: state.text("dashboard.gpu_series"),
            color: theme.palette.chart_gpu,
            values: &gpu,
            unit: "%",
        },
    ];
    sparkline_chart(
        ui,
        theme,
        state.text("dashboard.util_chart"),
        state.text("dashboard.chart_waiting"),
        (UTIL_CHART_MIN, UTIL_CHART_MAX),
        &series,
    );
}

// Tam genişlikli WMI bilgi şeridi ve fan hızı özet kartını çizer / Renders full-width fan summary row
pub fn render_hardware_row(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    snap: &MonitorSnapshot,
) {
    if snap.hardware.is_none() && snap.hardware_error.is_some() {
        render_wmi_notice(ui, state, theme);
        ui.add_space(theme.config.spacing.sm);
    }
    render_fan_summary_card(ui, state, theme, snap);
}

fn render_wmi_notice(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    theme.banner_frame(theme.palette.warning).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(
                IconId::Alert,
                theme.config.layout.icon_md,
                theme.palette.warning,
            ));
            ui.label(
                RichText::new(state.text("dashboard.wmi_readonly_notice"))
                    .color(theme.palette.text_primary),
            );
        });
    });
}

fn render_fan_summary_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    snap: &MonitorSnapshot,
) {
    let p = &theme.palette;
    let na = state.text("probe.not_available");
    let cpu_rpm = format_rpm(snap.hardware.as_ref().and_then(|h| h.cpu_fan_rpm), na);
    let gpu_rpm = format_rpm(snap.hardware.as_ref().and_then(|h| h.gpu_fan_rpm), na);
    let mode_label = fan_mode_label(state);
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.add(tinted_icon(IconId::Fan, theme.config.layout.icon_md, p.chart_fan));
            ui.label(
                RichText::new(state.text("dashboard.fans_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
            status_pill(ui, theme, IconId::Fan, mode_label, p.chart_fan);
        });
        ui.add_space(theme.config.spacing.sm);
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
    });
}

fn fan_mode_label(state: &UiState) -> &str {
    match state.active_fan_mode {
        FanMode::Auto => state.text("fan.mode_auto"),
        FanMode::Manual { .. } => state.text("fan.mode_manual"),
        FanMode::Curve { .. } => state.text("fan.mode_curve"),
        FanMode::MaxFan => state.text("fan.mode_max"),
    }
}

fn format_rpm(rpm: Option<u32>, fallback: &str) -> String {
    rpm.map(|r| format!("{r} RPM"))
        .unwrap_or_else(|| fallback.to_string())
}

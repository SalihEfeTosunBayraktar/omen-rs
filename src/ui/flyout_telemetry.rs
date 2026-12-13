use egui::{Color32, CornerRadius, Frame, Label, Margin, RichText, Stroke, Ui};

use crate::model::telemetry::MonitorSnapshot;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::UiState;
use crate::ui::theme_bridge::ThemeBridge;

const MB_PER_GB: f64 = 1024.0;
const PERCENT_MAX: f64 = 100.0;
const TELEMETRY_ICON_SIZE: f32 = 13.0;
const STRIP_PAD_X: i8 = 10;
const STRIP_PAD_Y: i8 = 8;

struct TelemetryCell<'a> {
    icon: IconId,
    label: &'a str,
    primary: &'a str,
    sub: &'a str,
    accent: Color32,
}

// 4 eşit sütunlu kompakt canlı telemetri şeridi (CPU, GPU, RAM, FAN) / 4-col compact telemetry strip
pub fn render_telemetry_strip(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    snap: &MonitorSnapshot,
) {
    let frame = Frame::new()
        .fill(theme.palette.surface)
        .stroke(Stroke::new(theme.config.layout.stroke_width, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.config.radii.md as u8))
        .inner_margin(Margin::symmetric(STRIP_PAD_X, STRIP_PAD_Y));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (cpu_val, cpu_sub) = format_cpu(state, snap);
        let (gpu_val, gpu_sub) = format_gpu(state, snap);
        let (ram_val, ram_sub) = format_ram(snap);
        let (fan_val, fan_sub) = format_fan(state, snap);
        let p = &theme.palette;
        let cells = [
            TelemetryCell { icon: IconId::Cpu, label: state.text("flyout.col_cpu"), primary: &cpu_val, sub: &cpu_sub, accent: p.chart_cpu },
            TelemetryCell { icon: IconId::Gpu, label: state.text("flyout.col_gpu"), primary: &gpu_val, sub: &gpu_sub, accent: p.chart_gpu },
            TelemetryCell { icon: IconId::Memory, label: state.text("flyout.col_ram"), primary: &ram_val, sub: &ram_sub, accent: p.primary },
            TelemetryCell { icon: IconId::Fan, label: state.text("flyout.col_fan"), primary: &fan_val, sub: &fan_sub, accent: p.chart_fan },
        ];
        ui.columns(4, |cols| {
            for (idx, cell) in cells.iter().enumerate() {
                render_cell(&mut cols[idx], theme, cell);
            }
        });
    });
}

fn render_cell(ui: &mut Ui, theme: &ThemeBridge, cell: &TelemetryCell<'_>) {
    let p = &theme.palette;
    let typo = &theme.config.typography;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
            ui.add(tinted_icon(cell.icon, TELEMETRY_ICON_SIZE, cell.accent));
            ui.add(
                Label::new(
                    RichText::new(cell.label)
                        .size(typo.caption)
                        .color(p.text_muted)
                        .strong(),
                )
                .truncate(),
            );
        });
        ui.add(
            Label::new(
                RichText::new(cell.primary)
                    .size(typo.mono_metric)
                    .monospace()
                    .color(p.text_primary)
                    .strong(),
            )
            .truncate(),
        );
        ui.add(
            Label::new(
                RichText::new(cell.sub)
                    .size(typo.caption)
                    .monospace()
                    .color(p.text_muted),
            )
            .truncate(),
        );
    });
}

fn format_cpu(state: &UiState, snap: &MonitorSnapshot) -> (String, String) {
    let cpu = &snap.telemetry.cpu;
    let primary = cpu
        .temp_celsius
        .map(|t| format!("{t:.0}°C"))
        .unwrap_or_else(|| state.text("common.unavailable").to_string());
    let sub = format!("{:.0}%", cpu.usage_percent);
    (primary, sub)
}

fn format_gpu(state: &UiState, snap: &MonitorSnapshot) -> (String, String) {
    let na = state.text("common.unavailable");
    match snap.telemetry.gpu.as_ref() {
        Some(gpu) => {
            let primary = gpu
                .temp_celsius
                .map(|t| format!("{t}°C"))
                .unwrap_or_else(|| na.to_string());
            let sub = match (gpu.utilization_percent, gpu.power_watts) {
                (Some(u), Some(w)) => format!("{u}% · {w:.0}W"),
                (Some(u), None) => format!("{u}%"),
                (None, Some(w)) => format!("{w:.0}W"),
                (None, None) => na.to_string(),
            };
            (primary, sub)
        }
        None => (na.to_string(), na.to_string()),
    }
}

fn format_ram(snap: &MonitorSnapshot) -> (String, String) {
    let mem = &snap.telemetry.memory;
    let used_gb = mem.used_mb / MB_PER_GB;
    let pct = if mem.total_mb > 0.0 {
        (mem.used_mb / mem.total_mb * PERCENT_MAX).round()
    } else {
        0.0
    };
    (format!("{used_gb:.1} GB"), format!("{pct:.0}%"))
}

fn format_fan(state: &UiState, snap: &MonitorSnapshot) -> (String, String) {
    let hw = snap.hardware.as_ref();
    let cpu_rpm = hw.and_then(|h| h.cpu_fan_rpm);
    let gpu_rpm = hw.and_then(|h| h.gpu_fan_rpm);
    match (cpu_rpm, gpu_rpm) {
        (Some(c), Some(g)) => (format!("{c}"), format!("{g} RPM")),
        (Some(c), None) => (format!("{c}"), "RPM".to_string()),
        (None, Some(g)) => (format!("{g}"), "RPM".to_string()),
        (None, None) => (
            state.text("probe.not_available").to_string(),
            state.text("common.unavailable").to_string(),
        ),
    }
}

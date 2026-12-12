use egui::Ui;

use crate::config::theme_tokens::LayoutTokens;
use crate::model::telemetry::{MonitorSnapshot, PowerSource};
use crate::ui::dashboard_panels::{render_charts_grid, render_hardware_row};
use crate::ui::guard_banner::render_thermal_guard_banner;
use crate::ui::icons::IconId;
use crate::ui::state::UiState;
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::widgets::{metric_card, page_heading, state_panel, MetricCardSpec};

const MB_PER_GB: f64 = 1024.0;
const PERCENT_MAX: f32 = 100.0;
const CPU_SUFFIX_MARKERS: &[&str] = &[" w/", " with "];
const GPU_VENDOR_PREFIXES: &[&str] = &["NVIDIA GeForce ", "NVIDIA ", "AMD Radeon "];
const GPU_MODEL_SUFFIXES: &[&str] = &[" Laptop GPU", " Graphics"];

// İçerik genişliğine göre KPI ızgara sütun sayısını hesaplar / Computes KPI grid column count for content width
pub fn kpi_grid_columns(available_width: f32, layout: &LayoutTokens) -> usize {
    if available_width >= layout.desktop_grid_breakpoint {
        4
    } else if available_width >= layout.tablet_grid_breakpoint {
        2
    } else {
        1
    }
}

// Ana sistem izleme görünümünü çizer / Renders main live telemetry dashboard view
pub fn render_dashboard(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    page_heading(ui, theme, state.text("dashboard.title"));
    let Some(snapshot) = state.snapshot.as_ref() else {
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
    render_thermal_guard_banner(ui, state, theme, &snapshot.thermal_guard_status);
    render_kpi_grid(ui, state, theme, snapshot);
    ui.add_space(theme.config.spacing.md);
    render_charts_grid(ui, state, theme);
    ui.add_space(theme.config.spacing.md);
    render_hardware_row(ui, state, theme, snapshot);
}

fn render_kpi_grid(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    snap: &MonitorSnapshot,
) {
    let cols = kpi_grid_columns(ui.available_width(), &theme.config.layout);
    let gap = theme.config.spacing.sm;
    ui.columns(cols, |columns| {
        render_cpu_card(&mut columns[0], state, theme, snap);
        if cols < 4 {
            columns[0].add_space(gap);
        }
        render_gpu_card(&mut columns[1 % cols], state, theme, snap);
        if cols < 4 {
            columns[1 % cols].add_space(gap);
        }
        render_ram_card(&mut columns[2 % cols], state, theme, snap);
        if cols == 1 {
            columns[0].add_space(gap);
        }
        render_battery_card(&mut columns[3 % cols], state, theme, snap);
    });
}

fn render_cpu_card(ui: &mut Ui, state: &UiState, theme: &ThemeBridge, snap: &MonitorSnapshot) {
    let cpu = &snap.telemetry.cpu;
    let temp = cpu
        .temp_celsius
        .map(|t| format!("{t:.1} °C"))
        .unwrap_or_else(|| state.text("probe.not_available").to_string());
    let primary = format!("{:.1}%", cpu.usage_percent);
    let sub = format!("{temp} · {}", short_cpu_brand(&cpu.brand));
    let spec = MetricCardSpec {
        icon: IconId::Cpu,
        title: state.text("dashboard.cpu_card"),
        primary_value: &primary,
        subtitle: &sub,
        accent: theme.palette.chart_cpu,
        progress: Some(cpu.usage_percent / PERCENT_MAX),
    };
    metric_card(ui, theme, &spec);
}

fn render_gpu_card(ui: &mut Ui, state: &UiState, theme: &ThemeBridge, snap: &MonitorSnapshot) {
    let (primary, sub, ratio) = match snap.telemetry.gpu.as_ref() {
        Some(gpu) => {
            let temp = gpu
                .temp_celsius
                .map(|t| format!("{t} °C"))
                .unwrap_or_else(|| state.text("probe.not_available").to_string());
            let util = gpu.utilization_percent.unwrap_or(0);
            let power = gpu
                .power_watts
                .map(|w| format!("{w:.1} W"))
                .unwrap_or_else(|| state.text("dashboard.power_na").to_string());
            let name = short_gpu_name(&gpu.name);
            (temp, format!("{util}% · {power} · {name}"), Some(util as f32 / PERCENT_MAX))
        }
        None => (
            state.text("probe.not_available").to_string(),
            state.text("probe.gpu_unavailable").to_string(),
            None,
        ),
    };
    let spec = MetricCardSpec {
        icon: IconId::Gpu,
        title: state.text("dashboard.gpu_card"),
        primary_value: &primary,
        subtitle: &sub,
        accent: theme.palette.chart_gpu,
        progress: ratio,
    };
    metric_card(ui, theme, &spec);
}

fn render_ram_card(ui: &mut Ui, state: &UiState, theme: &ThemeBridge, snap: &MonitorSnapshot) {
    let mem = &snap.telemetry.memory;
    let used_gb = mem.used_mb / MB_PER_GB;
    let total_gb = mem.total_mb / MB_PER_GB;
    let ratio = if mem.total_mb > 0.0 {
        (mem.used_mb / mem.total_mb) as f32
    } else {
        0.0
    };
    let primary = format!("{used_gb:.1} GB");
    let sub = format!("{:.0}% · {total_gb:.1} GB", ratio * PERCENT_MAX);
    let spec = MetricCardSpec {
        icon: IconId::Memory,
        title: state.text("dashboard.ram_card"),
        primary_value: &primary,
        subtitle: &sub,
        accent: theme.palette.primary,
        progress: Some(ratio),
    };
    metric_card(ui, theme, &spec);
}

fn render_battery_card(ui: &mut Ui, state: &UiState, theme: &ThemeBridge, snap: &MonitorSnapshot) {
    let power = &snap.telemetry.power;
    let src_label = match power.source {
        PowerSource::Ac => state.text("probe.power_ac"),
        PowerSource::Battery => state.text("probe.power_battery"),
        PowerSource::Unknown => state.text("probe.power_unknown"),
    };
    let primary = power
        .battery_percent
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| state.text("probe.not_available").to_string());
    let accent = if power.source == PowerSource::Ac {
        theme.palette.success
    } else {
        theme.palette.warning
    };
    let spec = MetricCardSpec {
        icon: IconId::Battery,
        title: state.text("dashboard.battery_card"),
        primary_value: &primary,
        subtitle: src_label,
        accent,
        progress: power.battery_percent.map(|p| p as f32 / PERCENT_MAX),
    };
    metric_card(ui, theme, &spec);
}

// Dahili grafik eklerini atarak CPU modelini kart genişliğine sığdırır / Trims APU graphics suffix
pub fn short_cpu_brand(brand: &str) -> &str {
    let trimmed = brand.trim();
    for marker in CPU_SUFFIX_MARKERS {
        if let Some((head, _)) = trimmed.split_once(marker) {
            return head.trim();
        }
    }
    trimmed
}

// Üretici öneklerini sadeleştirerek GPU modelini tek satırda okunur tutar / Condenses GPU model label
pub fn short_gpu_name(name: &str) -> &str {
    let mut s = name.trim();
    for prefix in GPU_VENDOR_PREFIXES {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
            break;
        }
    }
    for suffix in GPU_MODEL_SUFFIXES {
        if let Some(rest) = s.strip_suffix(suffix) {
            s = rest.trim();
            break;
        }
    }
    s
}

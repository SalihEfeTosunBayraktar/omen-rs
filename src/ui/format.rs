use crate::model::hardware::FanMode;
use crate::model::telemetry::{MonitorSnapshot, PowerSource};
use crate::model::watchdog::{ThermalGuardReason, ThermalGuardStatus};
use crate::service::curve_evaluator::{estimate_rpm_for_pct, evaluate_speed_pct, is_zero_rpm_allowed};
use crate::ui::state::UiState;

const MB_PER_GB: f64 = 1024.0;
pub const LOW_BATTERY_PCT: u8 = 25;

// One telemetry column: caption label, primary value and a quiet secondary value
pub struct Metric {
    pub label: String,
    pub value: String,
    pub sub: String,
}

pub fn telemetry_metrics(state: &UiState, snap: &MonitorSnapshot) -> [Metric; 4] {
    let na = state.text("common.unavailable").to_string();
    let tel = &snap.telemetry;
    let cpu_value = tel.cpu.temp_celsius.map_or_else(|| na.clone(), |t| format!("{t:.0}°"));
    let gpu = tel.gpu.as_ref();
    let gpu_value = gpu.and_then(|g| g.temp_celsius).map_or_else(|| na.clone(), |t| format!("{t}°"));
    let gpu_sub = gpu.and_then(|g| g.utilization_percent).map_or_else(|| na.clone(), |u| format!("{u}%"));
    let mem = &tel.memory;
    let mem_pct = if mem.total_mb > 0.0 { mem.used_mb / mem.total_mb * 100.0 } else { 0.0 };
    let hw = snap.hardware.as_ref();
    let fan_rpm = hw.and_then(|h| h.cpu_fan_rpm.max(h.gpu_fan_rpm));
    let metric = |key: &str, value: String, sub: String| Metric { label: state.text(key).to_string(), value, sub };
    [
        metric("flyout.col_cpu", cpu_value, format!("{:.0}%", tel.cpu.usage_percent)),
        metric("flyout.col_gpu", gpu_value, gpu_sub),
        metric("flyout.col_ram", format!("{:.1}", mem.used_mb / MB_PER_GB), format!("{mem_pct:.0}%")),
        metric("flyout.col_fan", fan_rpm.map_or_else(|| na.clone(), |r| r.to_string()), state.text("flyout.rpm").to_string()),
    ]
}

// Segment index of the active fan mode: Auto, Manual, Curve, Max
pub fn fan_mode_index(mode: FanMode) -> usize {
    match mode {
        FanMode::Auto => 0,
        FanMode::Manual { .. } => 1,
        FanMode::Curve { .. } => 2,
        FanMode::MaxFan => 3,
    }
}

pub fn estimated_rpm(state: &UiState, level: u8) -> u32 {
    u32::from(level) * state.bundle.app.wmi.rpm_multiplier
}

// "62° → 45% · ~2600" readout of where the active curve sits right now
pub fn curve_readout(state: &UiState) -> String {
    let Some(temp) = state.live_curve_temp() else {
        return state.text("common.unavailable").to_string();
    };
    let pct = evaluate_speed_pct(&state.fan_curve, temp);
    let (min, max) = state.fan_bounds();
    let safety = &state.bundle.app.fan_safety;
    let zero = is_zero_rpm_allowed(Some(temp), safety.zero_rpm_max_temp_c);
    let rpm = estimate_rpm_for_pct(pct, min, max, safety.auto_level, zero, state.bundle.app.wmi.rpm_multiplier);
    format!("{temp:.0}° → {pct}% · ~{rpm}")
}

pub fn max_fan_readout(state: &UiState) -> String {
    let hw = state.snapshot.as_ref().and_then(|s| s.hardware.as_ref());
    let na = state.text("common.unavailable");
    let cpu = hw.and_then(|h| h.cpu_fan_rpm).map_or_else(|| na.to_string(), |r| r.to_string());
    let gpu = hw.and_then(|h| h.gpu_fan_rpm).map_or_else(|| na.to_string(), |r| r.to_string());
    format!("{} {cpu} · {} {gpu} {}", state.text("flyout.col_cpu"), state.text("flyout.col_gpu"), state.text("flyout.rpm"))
}

// Battery text and whether it deserves the warning tone
pub fn battery_text(state: &UiState) -> Option<(String, bool)> {
    let power = &state.snapshot.as_ref()?.telemetry.power;
    let src = match power.source {
        PowerSource::Ac => "flyout.power_ac",
        PowerSource::Battery => "flyout.power_battery",
        PowerSource::Unknown => "probe.power_unknown",
    };
    let low = power.source == PowerSource::Battery && power.battery_percent.is_some_and(|p| p <= LOW_BATTERY_PCT);
    let pct = power.battery_percent.map_or_else(|| state.text("common.unavailable").to_string(), |p| format!("{p}%"));
    Some((format!("{pct} · {}", state.text(src)), low))
}

pub fn backlight_on(state: &UiState) -> Option<bool> {
    state.snapshot.as_ref()?.hardware.as_ref()?.backlight_on
}

// The single banner shown above the fan controls, most critical first
pub enum Banner {
    Guard(String),
    OghConfirm(String),
    Error(String),
    NonAdmin(String),
}

pub fn active_banner(state: &UiState) -> Option<Banner> {
    let snap = state.snapshot.as_ref()?;
    if let ThermalGuardStatus::Triggered { reason, .. } = snap.thermal_guard_status {
        let key = match reason {
            ThermalGuardReason::CpuOvertemp => "guard.reason_cpu",
            ThermalGuardReason::GpuOvertemp => "guard.reason_gpu",
            ThermalGuardReason::FanStall => "guard.reason_stall",
        };
        return Some(Banner::Guard(state.text(key).to_string()));
    }
    if state.pending_ogh_action.is_some() {
        return Some(Banner::OghConfirm(state.text("thermal.ogh_confirm_title").to_string()));
    }
    if let Some(fb) = state.feedback.as_ref().filter(|f| f.is_error) {
        let base = state.text(&fb.message_key);
        let text = fb.detail.as_ref().map_or_else(|| base.to_string(), |d| format!("{base} ({d})"));
        return Some(Banner::Error(text));
    }
    (!state.elevated).then(|| Banner::NonAdmin(state.text("flyout.non_admin_notice").to_string()))
}

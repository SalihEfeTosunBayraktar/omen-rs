use std::fmt::Write;

use crate::config::I18nCatalog;
use crate::model::hardware::{AdapterStatus, HardwareSnapshot, MuxMode, ThermalPolicyVersion};
use crate::model::telemetry::{MonitorSnapshot, PowerSource};

const DIVIDER: &str = "============================================================";

// --probe çıktısını merkezi i18n kataloğuyla biçimlendirir / Formats localized --probe CLI report
pub fn format_probe_report(
    snapshot: &MonitorSnapshot,
    i18n: &I18nCatalog,
    lang: &str,
    elevated: bool,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{DIVIDER}");
    let _ = writeln!(out, "{}", i18n.text(lang, "probe.header"));
    let _ = writeln!(out, "{DIVIDER}");
    append_system_section(&mut out, snapshot, i18n, lang);
    append_gpu_section(&mut out, snapshot, i18n, lang);
    append_power_section(&mut out, snapshot, i18n, lang);
    append_coexistence_section(&mut out, snapshot, i18n, lang);
    append_wmi_section(&mut out, snapshot, i18n, lang, elevated);
    out
}

fn write_kv(out: &mut String, i18n: &I18nCatalog, lang: &str, key: &str, value: &str) {
    let _ = writeln!(out, "  {}: {value}", i18n.text(lang, key));
}

fn append_system_section(out: &mut String, snap: &MonitorSnapshot, i18n: &I18nCatalog, lang: &str) {
    let na = i18n.text(lang, "probe.not_available");
    let _ = writeln!(out, "\n[{}]", i18n.text(lang, "probe.section_system"));
    write_kv(out, i18n, lang, "probe.hostname", &snap.telemetry.hostname);
    write_kv(out, i18n, lang, "probe.os", &snap.telemetry.os_version);
    let cpu_val = format!("{:.1}% ({})", snap.telemetry.cpu.usage_percent, snap.telemetry.cpu.brand);
    write_kv(out, i18n, lang, "probe.cpu_usage", &cpu_val);
    let temp = snap
        .telemetry
        .cpu
        .temp_celsius
        .map(|t| format!("{t:.1} C"))
        .unwrap_or_else(|| na.to_string());
    write_kv(out, i18n, lang, "probe.cpu_temp", &temp);
    let ram = format!("{:.0} / {:.0} MB", snap.telemetry.memory.used_mb, snap.telemetry.memory.total_mb);
    write_kv(out, i18n, lang, "probe.ram_usage", &ram);
}

fn append_gpu_section(out: &mut String, snap: &MonitorSnapshot, i18n: &I18nCatalog, lang: &str) {
    let na = i18n.text(lang, "probe.not_available");
    let _ = writeln!(out, "\n[{}]", i18n.text(lang, "probe.section_gpu"));
    let Some(gpu) = snap.telemetry.gpu.as_ref() else {
        let _ = writeln!(out, "  {}", i18n.text(lang, "probe.gpu_unavailable"));
        return;
    };
    write_kv(out, i18n, lang, "probe.gpu_name", &gpu.name);
    let temp = gpu.temp_celsius.map(|v| format!("{v} C")).unwrap_or_else(|| na.into());
    let util = gpu.utilization_percent.map(|v| format!("{v}%")).unwrap_or_else(|| na.into());
    let pwr = gpu.power_watts.map(|v| format!("{v:.1} W")).unwrap_or_else(|| na.into());
    let clk = gpu.graphics_clock_mhz.map(|v| format!("{v} MHz")).unwrap_or_else(|| na.into());
    let vram = match (gpu.vram_used_mb, gpu.vram_total_mb) {
        (Some(u), Some(t)) => format!("{u:.0} / {t:.0} MB"),
        _ => na.into(),
    };
    write_kv(out, i18n, lang, "probe.gpu_temp", &temp);
    write_kv(out, i18n, lang, "probe.gpu_util", &util);
    write_kv(out, i18n, lang, "probe.gpu_power", &pwr);
    write_kv(out, i18n, lang, "probe.gpu_vram", &vram);
    write_kv(out, i18n, lang, "probe.gpu_clock", &clk);
}

fn append_power_section(out: &mut String, snap: &MonitorSnapshot, i18n: &I18nCatalog, lang: &str) {
    let _ = writeln!(out, "\n[{}]", i18n.text(lang, "probe.section_power"));
    let src_key = match snap.telemetry.power.source {
        PowerSource::Ac => "probe.power_ac",
        PowerSource::Battery => "probe.power_battery",
        PowerSource::Unknown => "probe.power_unknown",
    };
    let pct = snap
        .telemetry
        .power
        .battery_percent
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| i18n.text(lang, "probe.not_available").into());
    write_kv(out, i18n, lang, "probe.power_source", i18n.text(lang, src_key));
    write_kv(out, i18n, lang, "probe.battery_percent", &pct);
}

fn append_coexistence_section(
    out: &mut String,
    snap: &MonitorSnapshot,
    i18n: &I18nCatalog,
    lang: &str,
) {
    let _ = writeln!(out, "\n[{}]", i18n.text(lang, "probe.section_coexistence"));
    if snap.coexistence.processes.is_empty() {
        let _ = writeln!(out, "  {}", i18n.text(lang, "probe.ogh_clean"));
        return;
    }
    write_kv(out, i18n, lang, "probe.ogh_running", &snap.coexistence.processes.len().to_string());
    for proc_info in &snap.coexistence.processes {
        let _ = writeln!(
            out,
            "    - {} (PID {}): {:.1} MB",
            proc_info.name, proc_info.pid, proc_info.working_set_mb
        );
    }
    write_kv(out, i18n, lang, "probe.ogh_ram_mb", &format!("{:.1} MB", snap.coexistence.total_ram_mb));
    if snap.coexistence.conflict_detected {
        let _ = writeln!(out, "  {}", i18n.text(lang, "probe.ogh_warning"));
    }
}

fn append_wmi_section(
    out: &mut String,
    snap: &MonitorSnapshot,
    i18n: &I18nCatalog,
    lang: &str,
    elevated: bool,
) {
    let _ = writeln!(out, "\n[{}]", i18n.text(lang, "probe.section_wmi"));
    write_kv(out, i18n, lang, "probe.elevated", format_bool(elevated, i18n, lang));
    if let Some(hw) = snap.hardware.as_ref() {
        append_wmi_details(out, hw, i18n, lang);
    } else if !elevated {
        let _ = writeln!(out, "  {}", i18n.text(lang, "probe.wmi_access_denied"));
    } else if let Some(err) = snap.hardware_error.as_ref() {
        write_kv(out, i18n, lang, "probe.wmi_error", err);
    }
}

fn append_wmi_details(out: &mut String, hw: &HardwareSnapshot, i18n: &I18nCatalog, lang: &str) {
    let na = i18n.text(lang, "probe.not_available");
    let policy = hw
        .design_data
        .as_ref()
        .map(|d| format_policy(d.thermal_policy, i18n, lang))
        .unwrap_or_else(|| na.into());
    write_kv(out, i18n, lang, "probe.policy_version", &policy);
    write_kv(out, i18n, lang, "probe.fan_count", &hw.fan_count.to_string());
    let table_txt = hw
        .fan_table
        .as_ref()
        .map(|t| format!("{}..{}", t.min_level, t.max_level))
        .unwrap_or_else(|| na.into());
    write_kv(out, i18n, lang, "probe.fan_table", &table_txt);
    let cpu_rpm = hw.cpu_fan_rpm.map(|r| format!("{r} RPM")).unwrap_or_else(|| na.into());
    let gpu_rpm = hw.gpu_fan_rpm.map(|r| format!("{r} RPM")).unwrap_or_else(|| na.into());
    write_kv(out, i18n, lang, "probe.fan_cpu_rpm", &cpu_rpm);
    write_kv(out, i18n, lang, "probe.fan_gpu_rpm", &gpu_rpm);
    append_wmi_extras(out, hw, i18n, lang, na);
}

fn append_wmi_extras(out: &mut String, hw: &HardwareSnapshot, i18n: &I18nCatalog, lang: &str, na: &str) {
    let max_fan = hw.max_fan_active.map(|b| format_bool(b, i18n, lang)).unwrap_or(na);
    write_kv(out, i18n, lang, "probe.max_fan_active", max_fan);
    let mux = hw.mux_mode.map(|m| format_mux(m, i18n, lang)).unwrap_or(na);
    write_kv(out, i18n, lang, "probe.mux_mode", mux);
    let bl = hw.backlight_on.map(|b| format_bool(b, i18n, lang)).unwrap_or(na);
    write_kv(out, i18n, lang, "probe.backlight", bl);
    let peak_lbl = i18n.text(lang, "thermal.gpu_peak_short");
    let gpu_p = hw
        .gpu_power
        .map(|g| {
            format!(
                "cTGP={} PPAB={} {}={}C",
                format_bool(g.ctgp_enabled, i18n, lang),
                g.ppab_level,
                peak_lbl,
                g.peak_temp_celsius
            )
        })
        .unwrap_or_else(|| na.into());
    write_kv(out, i18n, lang, "probe.gpu_ctgp", &gpu_p);
    let adp = hw.adapter_status.map(|a| format_adapter(a, i18n, lang)).unwrap_or(na);
    write_kv(out, i18n, lang, "probe.adapter_status", adp);
}

fn format_bool<'a>(val: bool, i18n: &'a I18nCatalog, lang: &str) -> &'a str {
    if val { i18n.text(lang, "probe.yes") } else { i18n.text(lang, "probe.no") }
}

fn format_policy(version: ThermalPolicyVersion, i18n: &I18nCatalog, lang: &str) -> String {
    match version {
        ThermalPolicyVersion::V0 => i18n.text(lang, "probe.policy_v0").to_string(),
        ThermalPolicyVersion::V1 => i18n.text(lang, "probe.policy_v1").to_string(),
        ThermalPolicyVersion::V2 => i18n.text(lang, "probe.policy_v2").to_string(),
        ThermalPolicyVersion::Unknown(code) => {
            format!("{} ({code})", i18n.text(lang, "probe.policy_unknown"))
        }
    }
}

fn format_mux<'a>(mux: MuxMode, i18n: &'a I18nCatalog, lang: &str) -> &'a str {
    match mux {
        MuxMode::Hybrid => i18n.text(lang, "thermal.mux_hybrid"),
        MuxMode::Discrete => i18n.text(lang, "thermal.mux_discrete"),
        MuxMode::Optimus => i18n.text(lang, "thermal.mux_optimus"),
        MuxMode::IntegratedOnly => i18n.text(lang, "thermal.mux_integrated"),
        MuxMode::Unknown(_) => i18n.text(lang, "thermal.mux_unknown"),
    }
}

fn format_adapter<'a>(status: AdapterStatus, i18n: &'a I18nCatalog, lang: &str) -> &'a str {
    match status {
        AdapterStatus::MeetsRequirement => i18n.text(lang, "probe.adapter_meets"),
        AdapterStatus::BelowRequirement => i18n.text(lang, "probe.adapter_below"),
        AdapterStatus::Battery => i18n.text(lang, "probe.power_battery"),
        AdapterStatus::Unknown(_) => i18n.text(lang, "probe.power_unknown"),
    }
}

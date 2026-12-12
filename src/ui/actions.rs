use crate::config::app_config::AppMetadata;
use crate::config::fan_curve_config::FanCurveSection;
use crate::model::fan_curve::{FanCurveConfig, FanCurvePresetId};
use crate::model::hardware::{GpuPowerPreset, ThermalProfile};
use crate::service::curve_evaluator::sanitize_curve;
use crate::ui::worker_protocol::WorkerCommand;

// Gezinme sekmeleri / Top-level desktop UI navigation tabs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Thermal,
    Settings,
}

impl NavTab {
    pub const ALL: [NavTab; 3] = [
        NavTab::Dashboard,
        NavTab::Thermal,
        NavTab::Settings,
    ];

    // --tab CLI argümanını config tab adlarından çözer / Resolves --tab CLI value from config
    pub fn from_cli_name(name: &str, meta: &AppMetadata) -> Option<Self> {
        if name.eq_ignore_ascii_case(&meta.tab_dashboard) {
            Some(Self::Dashboard)
        } else if name.eq_ignore_ascii_case(&meta.tab_thermal) {
            Some(Self::Thermal)
        } else if name.eq_ignore_ascii_case(&meta.tab_settings)
            || name.eq_ignore_ascii_case(&meta.tab_coexistence)
        {
            Some(Self::Settings)
        } else {
            None
        }
    }
}

// Arayüzden iş katmanına gönderilecek niyetler / Dispatched user actions from views
#[derive(Debug, Clone)]
pub enum UiAction {
    RefreshNow,
    ToggleTheme,
    SetTheme(String),
    SetLanguage(String),
    SelectTab(NavTab),
    SetSafeMode(bool),
    ApplyThermalProfile(ThermalProfile),
    ApplyFanAuto,
    ApplyFanManual { cpu_level: u8, gpu_level: u8 },
    ApplyFanCurve,
    CurveEdited,
    SelectCurvePreset(FanCurvePresetId),
    CreateFanProfile(String),
    SelectFanProfile(String),
    RenameFanProfile { id: String, new_name: String },
    DeleteFanProfile(String),
    SetMaxFan(bool),
    ApplyGpuPowerPreset(GpuPowerPreset),
    SetBacklight(bool),
    ConfirmPendingOghAction,
    CancelPendingOghAction,
    TerminateOghProcess { pid: u32, name: String },
    TerminateConflictingOgh,
    SetAutostartEnabled(bool),
    SetStartMinimized(bool),
    SetAutoApplyOnStartup(bool),
    SaveSettings,
    ResetSettings,
}

// Donanım yazma niyetini WorkerCommand komutuna dönüştürür / Maps write UiAction to WorkerCommand
pub fn translate_write_action(
    action: &UiAction,
    selected_profile: &mut ThermalProfile,
    fan_curve: &FanCurveConfig,
    curve_cfg: &FanCurveSection,
) -> Option<WorkerCommand> {
    match action {
        UiAction::ApplyThermalProfile(profile) => {
            *selected_profile = *profile;
            Some(WorkerCommand::SetThermalProfile(*profile))
        }
        UiAction::ApplyFanAuto => Some(WorkerCommand::SetFanAuto {
            restore_profile: Some(*selected_profile),
        }),
        UiAction::ApplyFanManual { cpu_level, gpu_level } => Some(WorkerCommand::SetFanManual {
            cpu_level: *cpu_level,
            gpu_level: *gpu_level,
        }),
        UiAction::ApplyFanCurve => Some(WorkerCommand::ApplyFanCurve {
            curve: sanitize_curve(fan_curve, curve_cfg),
        }),
        UiAction::SetMaxFan(enabled) => Some(WorkerCommand::SetMaxFan {
            enabled: *enabled,
            restore_profile: (!*enabled).then_some(*selected_profile),
        }),
        UiAction::ApplyGpuPowerPreset(preset) => Some(WorkerCommand::SetGpuPowerPreset(*preset)),
        UiAction::SetBacklight(enabled) => Some(WorkerCommand::SetBacklight(*enabled)),
        _ => None,
    }
}

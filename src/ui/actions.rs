use crate::config::app_config::AppMetadata;
use crate::config::fan_curve_config::FanCurveSection;
use crate::model::fan_curve::{FanCurveConfig, FanCurvePresetId};
use crate::model::hardware::{FanMode, ThermalProfile};
use crate::service::curve_evaluator::sanitize_curve;
use crate::ui::worker_protocol::WorkerCommand;

const PREVIEW_FAN_LEVEL: u8 = 28;

// Tepsi açılır penceresi görünümleri / Compact tray flyout views
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Main,
    Settings,
}

impl NavTab {
    pub const ALL: [NavTab; 2] = [NavTab::Main, NavTab::Settings];

    // --tab CLI argümanını config tab adlarından ve eski takma adlardan çözer / Resolves --tab CLI value
    pub fn from_cli_name(name: &str, meta: &AppMetadata) -> Option<Self> {
        if name.eq_ignore_ascii_case(&meta.tab_main)
            || name.eq_ignore_ascii_case(&meta.tab_dashboard)
            || name.eq_ignore_ascii_case(&meta.tab_thermal)
            || name.eq_ignore_ascii_case(&meta.tab_manual)
            || name.eq_ignore_ascii_case(&meta.tab_curve)
        {
            Some(Self::Main)
        } else if name.eq_ignore_ascii_case(&meta.tab_settings)
            || name.eq_ignore_ascii_case(&meta.tab_coexistence)
        {
            Some(Self::Settings)
        } else {
            None
        }
    }
}

// Yalnız --screenshot modunda önizleme fan modu / Preview fan mode strictly for --screenshot captures
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotPreviewMode {
    Manual,
    Curve,
}

impl ScreenshotPreviewMode {
    // --tab argümanından ekran görüntüsü önizleme modunu çözer / Resolves preview mode from --tab flag
    pub fn from_cli_name(name: &str, meta: &AppMetadata) -> Option<Self> {
        if name.eq_ignore_ascii_case(&meta.tab_manual) {
            Some(Self::Manual)
        } else if name.eq_ignore_ascii_case(&meta.tab_curve) {
            Some(Self::Curve)
        } else {
            None
        }
    }

    // Donanıma yazmadan görsel önizleme FanMode değeri üretir / Produces visual-only preview FanMode
    pub fn to_fan_mode(self) -> FanMode {
        match self {
            Self::Manual => FanMode::Manual {
                cpu_level: PREVIEW_FAN_LEVEL,
                gpu_level: PREVIEW_FAN_LEVEL,
            },
            Self::Curve => FanMode::Curve {
                cpu_level: PREVIEW_FAN_LEVEL,
                gpu_level: PREVIEW_FAN_LEVEL,
            },
        }
    }
}

// Arayüzden iş katmanına gönderilecek niyetler / Dispatched user actions from flyout views
#[derive(Debug, Clone)]
pub enum UiAction {
    RefreshNow,
    ToggleTheme,
    SetTheme(String),
    SetLanguage(String),
    SelectTab(NavTab),
    SetSafeMode(bool),
    SetConfirmOghOverride(bool),
    SetRefreshInterval(u64),
    ApplyThermalProfile(ThermalProfile),
    ApplyFanAuto,
    ApplyFanManual { cpu_level: u8, gpu_level: u8 },
    ApplyFanCurve,
    ToggleCurveChart,
    CurveEdited,
    SelectCurvePreset(FanCurvePresetId),
    CreateFanProfile(String),
    SelectFanProfile(String),
    RenameFanProfile { id: String, new_name: String },
    DeleteFanProfile(String),
    SetMaxFan(bool),
    SetBacklight(bool),
    ConfirmPendingOghAction,
    CancelPendingOghAction,
    TerminateOghProcess { pid: u32, name: String },
    TerminateConflictingOgh,
    SetAutostartEnabled(bool),
    SetStartMinimized(bool),
    SetAutoApplyOnStartup(bool),
    ResetSettings,
    ExitApp,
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
        UiAction::SetBacklight(enabled) => Some(WorkerCommand::SetBacklight(*enabled)),
        _ => None,
    }
}

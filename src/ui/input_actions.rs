use crate::config::keyboard_config::parse_hex_rgb;
use crate::model::fan_curve::{FanCurvePresetId, FanCurveSensor};
use crate::ui::actions::{NavTab, UiAction};
use crate::ui::format::{backlight_on, fan_mode_index};
use crate::ui::items::{FanAxis, HitTarget, SettingToggle};
use crate::ui::layout_main::THERMAL_PROFILES;
use crate::ui::layout_settings::LANGUAGES;
use crate::ui::state::{ActionFeedback, FeedbackOrigin, UiState};

// Translates a click on a hit target into UI actions; purely local edits are applied in place
pub fn click_actions(state: &mut UiState, target: HitTarget) -> Vec<UiAction> {
    match target {
        HitTarget::ThemeToggle => vec![UiAction::ToggleTheme],
        HitTarget::OpenSettings => vec![UiAction::SelectTab(NavTab::Settings)],
        HitTarget::Back => vec![UiAction::SelectTab(NavTab::Main)],
        HitTarget::Exit => vec![UiAction::ExitApp],
        HitTarget::FanMode(idx) => fan_mode_action(state, usize::from(idx)).into_iter().collect(),
        HitTarget::ThermalProfile(idx) => THERMAL_PROFILES
            .get(usize::from(idx))
            .map(|p| UiAction::ApplyThermalProfile(*p))
            .into_iter()
            .collect(),
        HitTarget::LinkFans => {
            state.link_manual_fans = !state.link_manual_fans;
            Vec::new()
        }
        HitTarget::Backlight => vec![UiAction::SetBacklight(!matches!(backlight_on(state), Some(true)))],
        HitTarget::KeyboardPanel => {
            state.keyboard_ui.expanded = !state.keyboard_ui.expanded;
            Vec::new()
        }
        HitTarget::KeyboardZone(idx) => {
            state.toggle_keyboard_zone(usize::from(idx));
            Vec::new()
        }
        HitTarget::KeyboardAllZones => {
            state.keyboard_ui.zone = None;
            Vec::new()
        }
        HitTarget::KeyboardPreset(idx) => keyboard_preset(state, usize::from(idx)).into_iter().collect(),
        HitTarget::DismissFeedback => {
            state.feedback = None;
            Vec::new()
        }
        HitTarget::OghConfirm => vec![UiAction::ConfirmPendingOghAction],
        HitTarget::OghCancel => vec![UiAction::CancelPendingOghAction],
        HitTarget::FanSlider(_) | HitTarget::KeyboardBrightness | HitTarget::CurveCanvas | HitTarget::ProfileInput => Vec::new(),
        other => curve_actions(state, other).unwrap_or_else(|| settings_actions(state, other)),
    }
}

fn keyboard_preset(state: &UiState, idx: usize) -> Option<UiAction> {
    let hex = state.bundle.app.keyboard.presets.get(idx)?;
    parse_hex_rgb(hex).map(UiAction::PickKeyboardColor)
}

fn fan_mode_action(state: &UiState, idx: usize) -> Option<UiAction> {
    if idx == fan_mode_index(state.active_fan_mode) {
        return None;
    }
    Some(match idx {
        0 => UiAction::ApplyFanAuto,
        1 => UiAction::ApplyFanManual { cpu_level: state.manual_cpu_level, gpu_level: state.manual_gpu_level },
        2 => UiAction::ApplyFanCurve,
        _ => UiAction::SetMaxFan(true),
    })
}

fn curve_actions(state: &mut UiState, target: HitTarget) -> Option<Vec<UiAction>> {
    let cfg = &state.bundle.app.fan_curve;
    let (min_h, max_h) = (cfg.min_hysteresis_c, cfg.max_hysteresis_c);
    let actions = match target {
        HitTarget::CurveToggle => vec![UiAction::ToggleCurveChart],
        HitTarget::CurvePreset(i) => FanCurvePresetId::ALL.get(usize::from(i)).map(|p| UiAction::SelectCurvePreset(*p)).into_iter().collect(),
        HitTarget::CurveSensor(i) => {
            state.fan_curve.sensor = FanCurveSensor::ALL.get(usize::from(i)).copied().unwrap_or_default();
            vec![UiAction::CurveEdited]
        }
        HitTarget::HysteresisDown | HitTarget::HysteresisUp => {
            let h = state.fan_curve.hysteresis_c;
            let next = if target == HitTarget::HysteresisUp { h.saturating_add(1) } else { h.saturating_sub(1) };
            state.fan_curve.hysteresis_c = next.clamp(min_h, max_h);
            vec![UiAction::CurveEdited]
        }
        _ => return profile_actions(state, target),
    };
    Some(actions)
}

fn profile_actions(state: &mut UiState, target: HitTarget) -> Option<Vec<UiAction>> {
    let active = state.active_fan_profile().map(|p| (p.id.clone(), p.name.clone()));
    let actions = match target {
        HitTarget::ProfileChip(i) => state.saved_fan_profiles().get(usize::from(i)).map(|p| UiAction::SelectFanProfile(p.id.clone())).into_iter().collect(),
        HitTarget::ProfileAdd => {
            state.profile_ui.start_create();
            Vec::new()
        }
        HitTarget::ProfileRename => {
            if let Some((id, name)) = active {
                state.profile_ui.start_rename(&id, &name);
            }
            Vec::new()
        }
        HitTarget::ProfileDelete => active.map(|(id, _)| UiAction::DeleteFanProfile(id)).into_iter().collect(),
        HitTarget::ProfileConfirm => confirm_profile_edit(state).into_iter().collect(),
        HitTarget::ProfileCancel => {
            state.profile_ui.cancel_editing();
            Vec::new()
        }
        _ => return None,
    };
    Some(actions)
}

// Ends the inline create/rename editor, producing the matching action for a non-empty name
pub fn confirm_profile_edit(state: &mut UiState) -> Option<UiAction> {
    let ui = &mut state.profile_ui;
    let action = if ui.creating {
        let name = ui.new_name.trim().to_string();
        (!name.is_empty()).then_some(UiAction::CreateFanProfile(name))
    } else {
        let id = ui.renaming_id.clone()?;
        let new_name = ui.rename_input.trim().to_string();
        (!new_name.is_empty()).then_some(UiAction::RenameFanProfile { id, new_name })
    };
    ui.cancel_editing();
    action
}

fn settings_actions(state: &UiState, target: HitTarget) -> Vec<UiAction> {
    let s = &state.bundle.user_settings;
    let action = match target {
        HitTarget::ThemeChip(i) => state.bundle.theme.theme_order.get(usize::from(i)).map(|id| UiAction::SetTheme(id.clone())),
        HitTarget::Language(i) => LANGUAGES.get(usize::from(i)).map(|l| UiAction::SetLanguage((*l).to_string())),
        HitTarget::Setting(SettingToggle::Autostart) => Some(UiAction::SetAutostartEnabled(!s.autostart_enabled)),
        HitTarget::Setting(SettingToggle::StartMinimized) => Some(UiAction::SetStartMinimized(!s.start_minimized)),
        HitTarget::Setting(SettingToggle::AutoApply) => Some(UiAction::SetAutoApplyOnStartup(!s.auto_apply_on_startup)),
        HitTarget::Setting(SettingToggle::SafeMode) => Some(UiAction::SetSafeMode(!s.safe_mode)),
        HitTarget::Setting(SettingToggle::ConfirmOgh) => Some(UiAction::SetConfirmOghOverride(!s.confirm_ogh_override)),
        HitTarget::OghEndConflicting => Some(UiAction::TerminateConflictingOgh),
        HitTarget::OghEnd(i) => ogh_process(state, usize::from(i)),
        HitTarget::ResetDefaults => Some(UiAction::ResetSettings),
        _ => None,
    };
    action.into_iter().collect()
}

fn ogh_process(state: &UiState, idx: usize) -> Option<UiAction> {
    let p = state.snapshot.as_ref()?.coexistence.processes.get(idx)?;
    Some(UiAction::TerminateOghProcess { pid: p.pid, name: p.name.clone() })
}

// Sets one manual fan level and mirrors it to the other fan when the sliders are linked
pub fn set_manual_level(state: &mut UiState, axis: FanAxis, level: u8) {
    let (min, max) = state.fan_bounds();
    let level = level.clamp(min, max);
    match axis {
        FanAxis::Cpu => state.manual_cpu_level = level,
        FanAxis::Gpu => state.manual_gpu_level = level,
    }
    if state.link_manual_fans {
        state.manual_cpu_level = level;
        state.manual_gpu_level = level;
    }
}

// Tray-menu fan writes need elevation; without it the flyout explains why instead of failing silently
pub fn tray_write_allowed(state: &mut UiState) -> bool {
    if state.elevated || state.is_safe_mode() {
        return true;
    }
    state.feedback = Some(ActionFeedback::err("error.access_denied", None, FeedbackOrigin::Elevation));
    false
}

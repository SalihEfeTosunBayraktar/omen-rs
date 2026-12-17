use crate::service::AutostartService;
use crate::ui::state::{UiAction, UiState, WorkerCommand};
use crate::ui::worker::WorkerHandle;

// Arayüzden gelen eylem listesini uygular; çıkış istendiyse true döner / Dispatches actions -> exit flag
pub fn dispatch_ui_actions(
    state: &mut UiState,
    worker: &WorkerHandle,
    autostart: Option<&AutostartService>,
    actions: Vec<UiAction>,
) -> bool {
    let mut exit_requested = false;
    for action in actions {
        if matches!(action, UiAction::ExitApp) {
            exit_requested = true;
            continue;
        }
        dispatch_ui_action(state, worker, autostart, action);
    }
    exit_requested
}

fn dispatch_ui_action(
    state: &mut UiState,
    worker: &WorkerHandle,
    autostart: Option<&AutostartService>,
    action: UiAction,
) {
    match action {
        UiAction::RefreshNow => worker.send(WorkerCommand::RefreshNow),
        UiAction::ToggleTheme => {
            state.toggle_theme();
            state.persist_quick_change();
        }
        UiAction::SetTheme(theme_name) => {
            state.set_theme(&theme_name);
            state.persist_quick_change();
        }
        UiAction::SetLanguage(lang) => {
            state.set_language(&lang);
            state.persist_quick_change();
        }
        UiAction::SelectTab(tab) => state.set_tab(tab),
        UiAction::SetSafeMode(enabled) => {
            state.set_safe_mode_local(enabled);
            state.persist_quick_change();
            worker.send(WorkerCommand::SetSafeMode(enabled));
        }
        UiAction::ConfirmPendingOghAction => {
            if let Some(cmd) = state.confirm_pending_ogh_action() {
                state.persist_applied_command(&cmd);
                worker.send(cmd);
            }
        }
        UiAction::CancelPendingOghAction => state.cancel_pending_ogh_action(),
        other => dispatch_settings_or_write_action(state, worker, autostart, other),
    }
}

fn dispatch_settings_or_write_action(
    state: &mut UiState,
    worker: &WorkerHandle,
    autostart: Option<&AutostartService>,
    action: UiAction,
) {
    match action {
        UiAction::SetConfirmOghOverride(enabled) => {
            let _ = state.set_confirm_ogh_override(enabled);
        }
        UiAction::SetRefreshInterval(ms) => {
            if let Ok(clamped) = state.set_refresh_interval(ms) {
                worker.send(WorkerCommand::SetRefreshInterval(clamped));
            }
        }
        UiAction::TerminateOghProcess { pid, name } => {
            worker.send(WorkerCommand::TerminateOghProcess { pid, name });
        }
        UiAction::TerminateConflictingOgh => {
            worker.send(WorkerCommand::TerminateConflictingOgh);
        }
        UiAction::SetAutostartEnabled(on) => {
            let _ = state.set_autostart_enabled(on, autostart);
        }
        UiAction::SetStartMinimized(min) => {
            let _ = state.set_start_minimized(min, autostart);
        }
        UiAction::SetAutoApplyOnStartup(on) => {
            let _ = state.set_auto_apply_on_startup(on);
        }
        UiAction::ResetSettings => {
            if let Ok(ms) = state.reset_settings_with_autostart(autostart) {
                sync_worker_preferences(state, worker, ms);
            }
        }
        other => dispatch_curve_or_write_action(state, worker, other),
    }
}

fn dispatch_curve_or_write_action(
    state: &mut UiState,
    worker: &WorkerHandle,
    action: UiAction,
) {
    match action {
        UiAction::ToggleCurveChart => {
            state.toggle_curve_chart_expanded();
            state.persist_quick_change();
        }
        UiAction::CurveEdited => auto_save_and_apply_curve(state, worker),
        UiAction::PickKeyboardColor(rgb) => state.pick_keyboard_color(rgb).into_iter().for_each(|c| worker.send(c)),
        UiAction::ApplyKeyboardLighting => state.keyboard_write().into_iter().for_each(|c| worker.send(c)),
        UiAction::SelectCurvePreset(preset) => {
            state.select_curve_preset(preset);
            auto_save_and_apply_curve(state, worker);
        }
        UiAction::CreateFanProfile(name) => {
            let _ = state.create_fan_profile(&name);
        }
        UiAction::SelectFanProfile(id) => {
            if state.select_fan_profile(&id).is_ok() {
                auto_apply_fan_curve(state, worker);
            }
        }
        UiAction::RenameFanProfile { id, new_name } => {
            let _ = state.rename_fan_profile(&id, &new_name);
        }
        UiAction::DeleteFanProfile(id) => {
            let _ = state.delete_fan_profile(&id);
        }
        write_action => {
            if let Some(cmd) = state.try_translate_write(&write_action) {
                state.persist_applied_command(&cmd);
                worker.send(cmd);
            }
        }
    }
}

fn auto_save_and_apply_curve(state: &mut UiState, worker: &WorkerHandle) {
    let ogh_gated = state.bundle.user_settings.confirm_ogh_override && state.has_ogh_conflict();
    if state.auto_save_fan_curve(!ogh_gated).is_ok() {
        auto_apply_fan_curve(state, worker);
    }
}

// Yükseltilmiş ve güvenli mod kapalıysa düzenlenen eğriyi canlı uygular / Auto-applies curve when writable
fn auto_apply_fan_curve(state: &mut UiState, worker: &WorkerHandle) {
    if !state.elevated || state.is_safe_mode() {
        return;
    }
    if let Some(cmd) = state.try_translate_write(&UiAction::ApplyFanCurve) {
        state.persist_applied_command(&cmd);
        worker.send(cmd);
    }
}

fn sync_worker_preferences(state: &UiState, worker: &WorkerHandle, refresh_ms: u64) {
    worker.send(WorkerCommand::SetRefreshInterval(refresh_ms));
    worker.send(WorkerCommand::SetSafeMode(state.is_safe_mode()));
}

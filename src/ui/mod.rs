// Native Win32 + Direct2D/DirectWrite tray flyout
pub mod actions;
pub mod app_actions;
pub mod autostart_state;
pub mod color;
pub mod curve_plot;
pub mod d2d;
pub mod draw;
pub mod draw_curve;
pub mod emblem;
pub mod format;
pub mod geometry;
pub mod icons;
pub mod input_actions;
pub mod items;
pub mod keyboard_state;
pub mod layout;
pub mod layout_curve;
pub mod layout_keyboard;
pub mod layout_main;
pub mod layout_settings;
pub mod profile_state;
pub mod renderer;
pub mod screenshot;
pub mod settings_state;
pub mod state;
pub mod tray;
pub mod tray_icon;
pub mod tray_recovery;
pub mod window;
mod window_input;
mod window_proc;
mod window_run;
pub mod window_win32;
pub mod worker;

use std::path::PathBuf;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

use crate::config::ConfigBundle;
use crate::model::error::UiError;
use crate::model::hardware::FanMode;
use crate::ui::actions::{NavTab, ScreenshotPreviewMode};
use crate::ui::state::UiState;

// Desktop flyout launch options resolved from the command line
#[derive(Debug, Default, Clone)]
pub struct LaunchOptions {
    pub screenshot_path: Option<PathBuf>,
    pub initial_tab: Option<NavTab>,
    pub screenshot_preview: Option<ScreenshotPreviewMode>,
    pub start_minimized: bool,
}

// Effective hidden start: --show and --screenshot win, then --minimized, then the user setting
pub fn resolve_start_minimized(cli_minimized: bool, cli_show: bool, user_setting: bool, screenshot_mode: bool) -> bool {
    if screenshot_mode || cli_show {
        return false;
    }
    cli_minimized || user_setting
}

// Q37: the flyout is created hidden and appears at startup only for a non-minimized, interactive launch.
// Tray readiness plays no part: a missing tray icon is retried, never compensated by showing the window.
pub fn should_show_at_startup(start_minimized: bool, screenshot_mode: bool) -> bool {
    !start_minimized && !screenshot_mode
}

pub fn run_app(bundle: ConfigBundle, launch: LaunchOptions) -> Result<(), UiError> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let screenshot_mode = launch.screenshot_path.is_some();
    let instance = if screenshot_mode { None } else { Some(acquire_single_instance()?) };
    let state = build_initial_state(bundle, &launch);
    let result = window_run::run_flyout_loop(state, launch);
    if let Some(handle) = instance {
        unsafe { let _ = CloseHandle(handle); }
    }
    result
}

// A second interactive instance would fight the first over fan control, so it exits quietly
fn acquire_single_instance() -> Result<HANDLE, UiError> {
    let handle = unsafe { CreateMutexW(None, true, w!("Local\\omen-rs_single_instance")) }
        .map_err(|e| UiError::win("CreateMutexW", e))?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { let _ = CloseHandle(handle); }
        return Err(UiError("another omen-rs instance is already running".into()));
    }
    Ok(handle)
}

fn build_initial_state(bundle: ConfigBundle, launch: &LaunchOptions) -> UiState {
    let mut state = UiState::new(bundle);
    state.screenshot_mode = launch.screenshot_path.is_some();
    state.keyboard_ui.expanded = state.screenshot_mode;
    if let Some(tab) = launch.initial_tab {
        state.set_tab(tab);
    }
    let preview = launch.screenshot_preview.filter(|_| state.screenshot_mode).map(ScreenshotPreviewMode::to_fan_mode);
    if let Some(mode) = preview {
        state.active_fan_mode = mode;
        state.screenshot_preview_override = Some(mode);
        if let FanMode::Manual { cpu_level, gpu_level } = mode {
            state.manual_cpu_level = cpu_level;
            state.manual_gpu_level = gpu_level;
        }
        if matches!(mode, FanMode::Curve { .. }) {
            state.bundle.user_settings.curve_chart_expanded = true;
        }
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimized_logon_launch_never_shows_the_flyout() {
        let minimized = resolve_start_minimized(true, false, false, false);
        assert!(minimized);
        assert!(!should_show_at_startup(minimized, false));
    }

    #[test]
    fn plain_launch_follows_the_user_setting() {
        assert!(!should_show_at_startup(resolve_start_minimized(false, false, true, false), false));
        assert!(should_show_at_startup(resolve_start_minimized(false, false, false, false), false));
    }

    #[test]
    fn show_flag_overrides_minimized_preferences() {
        assert!(should_show_at_startup(resolve_start_minimized(true, true, true, false), false));
    }

    #[test]
    fn screenshot_mode_renders_offscreen_and_never_shows() {
        assert!(!should_show_at_startup(resolve_start_minimized(false, true, false, true), true));
    }
}

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::model::hardware::{FanMode, HardwareSnapshot};
use omen_rs::model::telemetry::{
    CoexistenceStats, CpuTelemetry, MemoryTelemetry, MonitorSnapshot, PowerSource, PowerTelemetry,
    SystemTelemetry,
};
use omen_rs::model::watchdog::{ThermalGuardStatus, WatchdogState};
use omen_rs::ui::actions::{NavTab, UiAction};
use omen_rs::ui::app_actions::dispatch_ui_actions;
use omen_rs::ui::input_actions::{click_actions, confirm_profile_edit, set_manual_level, tray_write_allowed};
use omen_rs::ui::items::{FanAxis, HitTarget, Kind, Layout, SettingToggle, TextStyle};
use omen_rs::ui::layout::compute_layout;
use omen_rs::ui::state::{UiState, WorkerCommand};
use omen_rs::ui::worker::WorkerHandle;

fn load_temp_bundle(tag: &str) -> (ConfigBundle, PathBuf) {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("omen_rs_flyout_ui_{tag}_{nonce}"));
    fs::create_dir_all(&dir).expect("temp dir creates");
    let config_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut bundle = ConfigLoader::load_from_dir(&config_dir).expect("config loads");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle.config_dir = dir.clone();
    (bundle, dir)
}

fn mock_worker() -> (WorkerHandle, mpsc::Receiver<WorkerCommand>) {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (_evt_tx, evt_rx) = mpsc::channel();
    (WorkerHandle::from_channels(cmd_tx, evt_rx), cmd_rx)
}

fn layout_of(state: &UiState) -> Layout {
    compute_layout(state, &|text: &str, _: TextStyle| text.chars().count() as f32 * 7.0)
}

fn sample_hardware() -> HardwareSnapshot {
    HardwareSnapshot {
        elevated: true, design_data: None, fan_count: 2, fan_table: None,
        cpu_fan_level: Some(24), gpu_fan_level: Some(24), cpu_fan_rpm: Some(2400), gpu_fan_rpm: Some(2400),
        max_fan_active: Some(false), gpu_power: None, mux_mode: None, backlight_on: Some(true), keyboard_colors: None, adapter_status: None,
    }
}

fn live_state(tag: &str) -> (UiState, PathBuf) {
    let (bundle, dir) = load_temp_bundle(tag);
    let mut state = UiState::new(bundle);
    state.elevated = true;
    state.snapshot = Some(MonitorSnapshot {
        telemetry: SystemTelemetry {
            hostname: "UI-TEST".into(),
            os_version: "Windows 11".into(),
            cpu: CpuTelemetry { brand: "CPU".into(), usage_percent: 12.0, temp_celsius: Some(55.0) },
            memory: MemoryTelemetry { used_mb: 8000.0, total_mb: 16000.0 },
            gpu: None,
            power: PowerTelemetry { source: PowerSource::Battery, battery_percent: Some(80) },
        },
        hardware: Some(sample_hardware()),
        hardware_error: None,
        coexistence: CoexistenceStats { processes: vec![], total_ram_mb: 0.0, conflict_detected: false },
        watchdog_state: WatchdogState::Idle,
        thermal_guard_status: ThermalGuardStatus::Monitoring,
    });
    (state, dir)
}

#[test]
fn every_view_lays_out_inside_the_flyout_and_hit_tests_its_controls() {
    let (mut state, dir) = live_state("layout");
    let modes = [FanMode::Auto, FanMode::Manual { cpu_level: 30, gpu_level: 30 }, FanMode::Curve { cpu_level: 30, gpu_level: 30 }, FanMode::MaxFan];
    state.bundle.user_settings.curve_chart_expanded = true;
    for mode in modes {
        state.active_fan_mode = mode;
        let layout = layout_of(&state);
        for item in &layout.items {
            assert!(item.rect.left >= 0.0 && item.rect.right <= layout.width + 0.5, "{:?} overflows in {mode:?}", item.kind);
            assert!(item.rect.bottom <= layout.height, "{:?} below frame in {mode:?}", item.kind);
        }
        let seg = layout.rect_of(HitTarget::FanMode(2)).expect("mode segment");
        assert_eq!(layout.hit_test(seg.center_x(), seg.center_y()), Some(HitTarget::FanMode(2)));
        assert!(layout.rect_of(HitTarget::Backlight).is_some(), "backlight toggle in footer");
    }
    state.active_tab = NavTab::Settings;
    let settings = layout_of(&state);
    assert!(settings.rect_of(HitTarget::Setting(SettingToggle::SafeMode)).is_some());
    assert!(settings.rect_of(HitTarget::ThemeChip(4)).is_some(), "all five theme chips are laid out");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn only_the_active_mode_panel_is_shown_and_curve_chart_collapses() {
    let (mut state, dir) = live_state("panels");
    state.active_fan_mode = FanMode::Auto;
    let auto = layout_of(&state);
    assert!(auto.rect_of(HitTarget::ThermalProfile(0)).is_some());
    assert!(auto.rect_of(HitTarget::FanSlider(FanAxis::Cpu)).is_none());
    state.active_fan_mode = FanMode::Curve { cpu_level: 30, gpu_level: 30 };
    let collapsed = layout_of(&state);
    assert!(collapsed.rect_of(HitTarget::CurveCanvas).is_none());
    state.bundle.user_settings.curve_chart_expanded = true;
    let expanded = layout_of(&state);
    assert!(expanded.rect_of(HitTarget::CurveCanvas).is_some());
    assert!(expanded.height > collapsed.height);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn non_admin_disables_fan_controls_and_shows_one_notice() {
    let (mut state, dir) = live_state("nonadmin");
    state.elevated = false;
    let layout = layout_of(&state);
    let seg = layout.items.iter().find(|i| i.target == Some(HitTarget::FanMode(1))).expect("segment");
    assert!(!seg.enabled);
    assert_eq!(layout.items.iter().filter(|i| matches!(i.kind, Kind::Banner(_))).count(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn clicks_map_to_actions_and_local_edits() {
    let (mut state, dir) = live_state("clicks");
    assert!(matches!(click_actions(&mut state, HitTarget::FanMode(3)).as_slice(), [UiAction::SetMaxFan(true)]));
    assert!(click_actions(&mut state, HitTarget::FanMode(0)).is_empty(), "re-selecting the active mode is a no-op");
    assert!(matches!(click_actions(&mut state, HitTarget::HysteresisUp).as_slice(), [UiAction::CurveEdited]));
    assert!(matches!(click_actions(&mut state, HitTarget::Backlight).as_slice(), [UiAction::SetBacklight(false)]));
    state.link_manual_fans = true;
    set_manual_level(&mut state, FanAxis::Cpu, 40);
    assert_eq!((state.manual_cpu_level, state.manual_gpu_level), (40, 40));
    click_actions(&mut state, HitTarget::LinkFans);
    set_manual_level(&mut state, FanAxis::Gpu, 30);
    assert_eq!((state.manual_cpu_level, state.manual_gpu_level), (40, 30));
    click_actions(&mut state, HitTarget::ProfileAdd);
    state.profile_ui.new_name.push_str("  quiet  ");
    assert!(matches!(confirm_profile_edit(&mut state), Some(UiAction::CreateFanProfile(name)) if name == "quiet"));
    assert!(!state.profile_ui.is_editing());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tray_writes_without_elevation_explain_instead_of_sending() {
    let (mut state, dir) = live_state("tray_gate");
    state.elevated = false;
    assert!(!tray_write_allowed(&mut state));
    assert_eq!(state.feedback.as_ref().map(|f| f.message_key.as_str()), Some("error.access_denied"));
    state.elevated = true;
    assert!(tray_write_allowed(&mut state));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn settings_auto_save_toggles_persist_immediately_and_exit_action_signals_shutdown() {
    let (bundle, dir) = load_temp_bundle("autosave_exit");
    let (worker, cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);
    let actions = vec![UiAction::SetConfirmOghOverride(true), UiAction::SetSafeMode(true)];
    assert!(!dispatch_ui_actions(&mut state, &worker, None, actions));
    assert!(state.bundle.user_settings.confirm_ogh_override && state.is_safe_mode());
    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app).expect("reload");
    assert!(reloaded.confirm_ogh_override && reloaded.safe_mode);
    assert!(cmd_rx.try_iter().any(|c| c == WorkerCommand::SetSafeMode(true)));
    assert!(dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::ExitApp]));
    assert!(state.settings_feedback.is_none(), "routine settings saves must not emit success toasts");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn curve_chart_toggle_persists_silently_and_defaults_collapsed() {
    let (bundle, dir) = load_temp_bundle("curve_collapse");
    let (worker, _cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);
    assert!(!state.bundle.user_settings.curve_chart_expanded);
    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::ToggleCurveChart]);
    assert!(state.bundle.user_settings.curve_chart_expanded && state.feedback.is_none());
    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app).expect("reload");
    assert!(reloaded.curve_chart_expanded);
    let _ = fs::remove_dir_all(&dir);
}

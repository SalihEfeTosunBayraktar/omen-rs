use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::backend::mock_bios::MockBiosTransport;
use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::model::hardware::HardwareSnapshot;
use omen_rs::model::telemetry::{
    CoexistenceStats, CpuTelemetry, MemoryTelemetry, MonitorSnapshot, PowerSource, PowerTelemetry,
    SystemTelemetry,
};
use omen_rs::model::watchdog::{ThermalGuardStatus, WatchdogState};
use omen_rs::service::hardware_discovery::discover_hardware;
use omen_rs::service::keyboard_lighting;
use omen_rs::service::FanController;
use omen_rs::ui::actions::UiAction;
use omen_rs::ui::app_actions::dispatch_ui_actions;
use omen_rs::ui::input_actions::click_actions;
use omen_rs::ui::items::{HitTarget, Kind, Layout, TextStyle};
use omen_rs::ui::layout::compute_layout;
use omen_rs::ui::state::{UiState, WorkerCommand};
use omen_rs::ui::worker::WorkerHandle;

fn load_temp_bundle(tag: &str) -> (ConfigBundle, PathBuf) {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("omen_rs_keyboard_{tag}_{nonce}"));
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
        max_fan_active: Some(false), gpu_power: None, mux_mode: None, backlight_on: Some(true), keyboard_colors: Some(ZONES.to_vec()), adapter_status: None,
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

const ZONES: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];

fn has_target(layout: &Layout, target: HitTarget) -> bool {
    layout.items.iter().any(|i| i.target == Some(target))
}

#[test]
fn discovery_reads_four_zones_and_skips_unsupported_boards() {
    let (bundle, dir) = load_temp_bundle("discover");
    let cfg = bundle.app.clone();
    let mock = MockBiosTransport::victus_8c9c(&cfg, 1);
    let snap = discover_hardware(&mock, &cfg).expect("discovery");
    assert_eq!(snap.keyboard_colors, Some(vec![[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]]));
    let types = &cfg.wmi.command_types;
    mock.set_response(cfg.wmi.commands.gaming, types.get_kbd_topology, Ok(vec![cfg.keyboard.per_key_topology, 0, 0, 0]));
    assert_eq!(discover_hardware(&mock, &cfg).expect("discovery").keyboard_colors, None);
    mock.set_response(cfg.wmi.commands.gaming, types.get_kbd_topology, Ok(vec![4, 0, 0, 0]));
    mock.set_response(cfg.wmi.commands.keyboard, types.get_color_table, Ok(vec![0; 128]));
    assert_eq!(discover_hardware(&mock, &cfg).expect("discovery").keyboard_colors, None);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn set_colors_writes_the_128_byte_table_and_respects_safe_mode() {
    let (bundle, dir) = load_temp_bundle("write");
    let cfg = bundle.app.clone();
    let ctrl = FanController::new(MockBiosTransport::victus_8c9c(&cfg, 1), cfg.clone(), false);
    keyboard_lighting::set_colors(&ctrl, &[[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]]).expect("write");
    let call = ctrl.bios().recorded_calls().pop().expect("one call");
    assert_eq!((call.cmd, call.cmd_type), (cfg.wmi.commands.keyboard, cfg.wmi.command_types.set_color_table));
    assert_eq!(call.payload.len(), 128);
    assert_eq!((call.payload[0], &call.payload[25..37]), (4, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12][..]));
    let locked = FanController::new(MockBiosTransport::victus_8c9c(&cfg, 1), cfg, true);
    assert!(keyboard_lighting::set_colors(&locked, &ZONES).is_err());
    assert!(locked.bios().recorded_calls().is_empty());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn panel_is_hidden_without_colour_support_and_expands_from_the_footer() {
    let (mut state, dir) = live_state("panel");
    assert!(has_target(&layout_of(&state), HitTarget::KeyboardPanel));
    assert!(!has_target(&layout_of(&state), HitTarget::KeyboardBrightness));
    click_actions(&mut state, HitTarget::KeyboardPanel);
    let layout = layout_of(&state);
    for target in [HitTarget::KeyboardZone(3), HitTarget::KeyboardAllZones, HitTarget::KeyboardPreset(7), HitTarget::KeyboardBrightness] {
        assert!(has_target(&layout, target), "{target:?} missing");
    }
    assert!(layout.items.iter().all(|i| i.rect.bottom <= layout.height + 0.5));
    let selected = layout.items.iter().filter(|i| matches!(i.kind, Kind::Swatch { selected: true, .. })).count();
    assert_eq!(selected, 0);
    if let Some(hw) = state.snapshot.as_mut().and_then(|s| s.hardware.as_mut()) {
        hw.keyboard_colors = None;
    }
    assert!(!has_target(&layout_of(&state), HitTarget::KeyboardPanel));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn picking_a_preset_paints_the_zone_scales_by_brightness_and_persists() {
    let (mut state, dir) = live_state("pick");
    let (worker, rx) = mock_worker();
    click_actions(&mut state, HitTarget::KeyboardZone(1));
    state.set_keyboard_brightness(50);
    let actions = click_actions(&mut state, HitTarget::KeyboardPreset(0));
    let preset = state.bundle.app.keyboard.presets[0].clone();
    assert!(matches!(actions.as_slice(), [UiAction::PickKeyboardColor(_)]));
    dispatch_ui_actions(&mut state, &worker, None, actions);
    let Ok(WorkerCommand::SetKeyboardColors(sent)) = rx.try_recv() else { panic!("no keyboard write") };
    let picked = omen_rs::config::keyboard_config::parse_hex_rgb(&preset).expect("preset");
    assert_eq!(sent[1], keyboard_lighting::scale_colors(&[picked], 50)[0]);
    assert_eq!(sent[0], [128, 0, 0]);
    let saved = UserSettings::load_or_default(&state.bundle.config_dir.join(&state.bundle.app.app.user_settings_file), &state.bundle.app).expect("reload");
    assert_eq!(saved.keyboard.brightness, 50);
    assert_eq!(saved.keyboard.zone_colors().map(|c| c[1]), Some(picked));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn startup_restore_runs_once_and_only_when_saved_colours_differ() {
    let (mut state, dir) = live_state("startup");
    state.bundle.user_settings.keyboard.set_zone_colors(&[[9, 9, 9]; 4]);
    let first = state.keyboard_startup_command();
    assert_eq!(first, Some(WorkerCommand::SetKeyboardColors(vec![[9, 9, 9]; 4])));
    assert_eq!(state.keyboard_startup_command(), None);
    let (mut fresh, dir2) = live_state("startup_off");
    fresh.bundle.user_settings.keyboard.set_zone_colors(&[[9, 9, 9]; 4]);
    fresh.bundle.user_settings.auto_apply_on_startup = false;
    assert_eq!(fresh.keyboard_startup_command(), None);
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(dir2);
}

#[test]
fn old_settings_without_keyboard_section_still_load() {
    let (bundle, dir) = load_temp_bundle("compat");
    let mut old = toml::to_string(&UserSettings::from_defaults(&bundle.app)).expect("encode");
    let cut = old.find("[keyboard]").expect("keyboard table");
    old.truncate(cut);
    let path = dir.join("user_settings.toml");
    fs::write(&path, old).expect("write");
    let loaded = UserSettings::load_or_default(&path, &bundle.app).expect("old file loads");
    assert_eq!((loaded.keyboard.colors.len(), loaded.keyboard.brightness), (0, 100));
    let _ = fs::remove_dir_all(dir);
}

fn set_reported_backlight(state: &mut UiState, on: bool) {
    if let Some(hw) = state.snapshot.as_mut().and_then(|s| s.hardware.as_mut()) {
        hw.backlight_on = Some(on);
    }
}

#[test]
fn toggle_with_zero_bios_reading_follows_last_written_state_and_persists_it() {
    let (mut state, dir) = live_state("backlight");
    let (worker, rx) = mock_worker();
    set_reported_backlight(&mut state, false);
    assert_eq!(state.keyboard_backlight_on(), Some(true), "unwritten + 0x00 reading uses the config default");
    let actions = click_actions(&mut state, HitTarget::Backlight);
    assert!(matches!(actions.as_slice(), [UiAction::SetBacklight(false)]));
    dispatch_ui_actions(&mut state, &worker, None, actions);
    assert_eq!(rx.try_recv(), Ok(WorkerCommand::SetBacklight(false)));
    assert_eq!(state.keyboard_backlight_on(), Some(false));
    let path = state.bundle.config_dir.join(&state.bundle.app.app.user_settings_file);
    let saved = UserSettings::load_or_default(&path, &state.bundle.app).expect("reload");
    assert_eq!(saved.keyboard.backlight, Some(false));
    set_reported_backlight(&mut state, true);
    assert_eq!(state.keyboard_backlight_on(), Some(true), "a reported 0xE4 always wins");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn backlight_startup_restore_runs_once_and_needs_a_saved_state() {
    let (mut state, dir) = live_state("backlight_startup");
    assert_eq!(state.backlight_startup_command(), None, "nothing saved yet");
    let (mut saved, dir2) = live_state("backlight_startup_saved");
    saved.bundle.user_settings.keyboard.backlight = Some(false);
    assert_eq!(saved.backlight_startup_command(), Some(WorkerCommand::SetBacklight(false)));
    assert_eq!(saved.backlight_startup_command(), None);
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(dir2);
}

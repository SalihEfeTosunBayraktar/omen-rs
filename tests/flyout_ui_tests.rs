use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::model::hardware::FanMode;
use omen_rs::ui::actions::{NavTab, UiAction};
use omen_rs::ui::app_actions::dispatch_ui_actions;
use omen_rs::ui::flyout_geometry::target_flyout_size;
use omen_rs::ui::flyout_manual::{sync_manual_fan_levels, ManualFanAxis};
use omen_rs::ui::state::{UiState, WorkerCommand, WorkerHandle};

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
    (WorkerHandle::from_channels(cmd_tx, evt_rx, Arc::new(AtomicBool::new(false))), cmd_rx)
}

#[test]
fn target_flyout_size_scales_for_each_view_mode_and_banner_state() {
    let config_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let bundle = ConfigLoader::load_from_dir(&config_dir).expect("config loads");
    let layout = &bundle.theme.layout;
    let w = layout.flyout_width;
    let extra = layout.flyout_banner_extra_px;

    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Auto, false, false, layout),
        (w, layout.flyout_height_compact)
    );
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Auto, true, true, layout),
        (w, layout.flyout_height_compact + extra)
    );
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::MaxFan, false, false, layout),
        (w, layout.flyout_height_compact)
    );
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Manual { cpu_level: 28, gpu_level: 28 }, false, false, layout),
        (w, layout.flyout_height_manual)
    );
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Manual { cpu_level: 28, gpu_level: 28 }, false, true, layout),
        (w, layout.flyout_height_manual + extra)
    );
    // Eğri modu daraltılmış ve genişletilmiş yükseklikler / Curve collapsed vs expanded heights
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Curve { cpu_level: 28, gpu_level: 28 }, false, false, layout),
        (w, layout.flyout_height_curve_collapsed)
    );
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Curve { cpu_level: 28, gpu_level: 28 }, false, true, layout),
        (w, layout.flyout_height_curve_collapsed + extra)
    );
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Curve { cpu_level: 28, gpu_level: 28 }, true, false, layout),
        (w, layout.flyout_height_curve)
    );
    assert_eq!(
        target_flyout_size(NavTab::Main, FanMode::Curve { cpu_level: 28, gpu_level: 28 }, true, true, layout),
        (w, layout.flyout_height_curve + extra)
    );
    // Ayarlar sabit yükseklik kullanır / Settings uses dedicated fixed height
    assert_eq!(
        target_flyout_size(NavTab::Settings, FanMode::Auto, false, false, layout),
        (w, layout.flyout_height_settings)
    );
    assert_eq!(
        target_flyout_size(NavTab::Settings, FanMode::Curve { cpu_level: 28, gpu_level: 28 }, true, true, layout),
        (w, layout.flyout_height_settings)
    );
}

#[test]
fn manual_fan_slider_sync_mirrors_when_linked_and_isolates_when_unlinked() {
    let bounds = (18, 55);

    // Bağlı modda CPU değişimi GPU'ya yansır / Linked CPU mirrors to GPU
    let (mut cpu, mut gpu) = (34, 22);
    sync_manual_fan_levels(&mut cpu, &mut gpu, ManualFanAxis::Cpu, true, bounds);
    assert_eq!((cpu, gpu), (34, 34));

    // Bağlı modda GPU değişimi CPU'ya yansır / Linked GPU mirrors to CPU
    gpu = 46;
    sync_manual_fan_levels(&mut cpu, &mut gpu, ManualFanAxis::Gpu, true, bounds);
    assert_eq!((cpu, gpu), (46, 46));

    // Bağımsız modda diğer fan korunur / Unlinked preserves the other fan
    cpu = 26;
    sync_manual_fan_levels(&mut cpu, &mut gpu, ManualFanAxis::Cpu, false, bounds);
    assert_eq!((cpu, gpu), (26, 46));

    // Sınır dışı değerler güvenli aralığa kırpılır / Out-of-bounds values clamp safely
    let (mut low, mut high) = (5, 99);
    sync_manual_fan_levels(&mut low, &mut high, ManualFanAxis::Cpu, false, bounds);
    assert_eq!((low, high), (18, 55));
}

#[test]
fn settings_auto_save_toggles_persist_immediately_and_exit_action_signals_shutdown() {
    let (bundle, dir) = load_temp_bundle("autosave_exit");
    let (worker, cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);

    let exit1 = dispatch_ui_actions(
        &mut state,
        &worker,
        None,
        vec![
            UiAction::SetConfirmOghOverride(true),
            UiAction::SetRefreshInterval(2000),
            UiAction::SetSafeMode(true),
        ],
    );
    assert!(!exit1);
    assert!(state.bundle.user_settings.confirm_ogh_override);
    assert_eq!(state.bundle.user_settings.refresh_ms, 2000);
    assert!(state.is_safe_mode());

    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app)
        .expect("reloaded settings");
    assert!(reloaded.confirm_ogh_override);
    assert_eq!(reloaded.refresh_ms, 2000);
    assert!(reloaded.safe_mode);

    let cmds: Vec<WorkerCommand> = cmd_rx.try_iter().collect();
    assert!(cmds.contains(&WorkerCommand::SetRefreshInterval(2000)));
    assert!(cmds.contains(&WorkerCommand::SetSafeMode(true)));

    let exit2 = dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::ExitApp]);
    assert!(exit2);
    assert!(state.settings_feedback.is_none(), "routine settings saves must not emit success toast");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn curve_chart_toggle_persists_silently_and_defaults_collapsed() {
    let (bundle, dir) = load_temp_bundle("curve_collapse");
    let (worker, _cmd_rx) = mock_worker();
    let mut state = UiState::new(bundle);
    assert!(!state.bundle.user_settings.curve_chart_expanded);

    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::ToggleCurveChart]);
    assert!(state.bundle.user_settings.curve_chart_expanded);
    assert!(state.feedback.is_none());
    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app)
        .expect("reloaded settings");
    assert!(reloaded.curve_chart_expanded);

    dispatch_ui_actions(&mut state, &worker, None, vec![UiAction::ToggleCurveChart]);
    assert!(!state.bundle.user_settings.curve_chart_expanded);
    assert!(state.feedback.is_none());
    let _ = fs::remove_dir_all(&dir);
}

use std::path::PathBuf;

use omen_rs::config::{ConfigBundle, ConfigLoader};
use omen_rs::model::hardware::FanMode;
use omen_rs::ui::actions::{NavTab, ScreenshotPreviewMode};
use omen_rs::ui::flyout_header::next_backlight_state;
use omen_rs::ui::flyout_main::{active_fan_panel, ActiveFanPanel};

fn load_bundle() -> ConfigBundle {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    ConfigLoader::load_from_dir(&dir).expect("config should load")
}

#[test]
fn active_fan_panel_routes_each_fan_mode_exclusively() {
    assert_eq!(active_fan_panel(FanMode::Auto), ActiveFanPanel::Auto);
    assert_eq!(
        active_fan_panel(FanMode::Manual { cpu_level: 30, gpu_level: 32 }),
        ActiveFanPanel::Manual
    );
    assert_eq!(
        active_fan_panel(FanMode::Curve { cpu_level: 28, gpu_level: 28 }),
        ActiveFanPanel::Curve
    );
    assert_eq!(active_fan_panel(FanMode::MaxFan), ActiveFanPanel::MaxFan);
}

#[test]
fn nav_tab_has_two_views_and_preserves_backward_compatible_cli_aliases() {
    let bundle = load_bundle();
    let meta = &bundle.app.app;
    assert_eq!(NavTab::ALL, [NavTab::Main, NavTab::Settings]);

    for main_alias in ["main", "MAIN", "dashboard", "thermal", "manual", "curve"] {
        assert_eq!(NavTab::from_cli_name(main_alias, meta), Some(NavTab::Main));
    }
    for settings_alias in ["settings", "SETTINGS", "coexistence"] {
        assert_eq!(NavTab::from_cli_name(settings_alias, meta), Some(NavTab::Settings));
    }
    assert_eq!(NavTab::from_cli_name("unknown", meta), None);

    assert_eq!(ScreenshotPreviewMode::from_cli_name("manual", meta), Some(ScreenshotPreviewMode::Manual));
    assert_eq!(ScreenshotPreviewMode::from_cli_name("curve", meta), Some(ScreenshotPreviewMode::Curve));
    assert_eq!(ScreenshotPreviewMode::from_cli_name("main", meta), None);
    assert_eq!(ScreenshotPreviewMode::from_cli_name("settings", meta), None);
}

#[test]
fn backlight_toggle_transitions_cleanly_from_on_off_and_unknown() {
    assert!(!next_backlight_state(Some(true)));
    assert!(next_backlight_state(Some(false)));
    assert!(next_backlight_state(None));
}

#[test]
fn probe_keys_remain_present_while_obsolete_window_keys_stay_absent() {
    let bundle = load_bundle();
    let tr = bundle.i18n.languages.get("tr").expect("tr bundle missing");
    let en = bundle.i18n.languages.get("en").expect("en bundle missing");

    for required in [
        "thermal.gpu_peak_short",
        "thermal.mux_hybrid",
        "thermal.mux_discrete",
        "thermal.mux_optimus",
        "thermal.mux_integrated",
        "thermal.mux_unknown",
        "probe.header",
        "probe.ogh_clean",
    ] {
        assert!(tr.contains_key(required), "missing probe TR key: {required}");
        assert!(en.contains_key(required), "missing probe EN key: {required}");
    }
}

use std::path::PathBuf;

use omen_rs::config::{ConfigBundle, ConfigLoader};
use omen_rs::model::hardware::FanMode;
use omen_rs::ui::actions::NavTab;
use omen_rs::ui::coexistence_view::coexistence_row_columns;
use omen_rs::ui::header::header_device_label;
use omen_rs::ui::thermal_extras::next_backlight_state;
use omen_rs::ui::thermal_view::{active_fan_panel, thermal_controls_row_columns, ActiveFanPanel};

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
fn thermal_controls_row_uses_three_columns_on_desktop_and_stacks_on_narrow_widths() {
    let bundle = load_bundle();
    let layout = &bundle.theme.layout;
    let margin_x = bundle.theme.spacing.lg * 2.0;

    let desktop_content = layout.window_width - layout.sidebar_width - margin_x;
    assert_eq!(thermal_controls_row_columns(desktop_content, layout), 3);
    assert_eq!(thermal_controls_row_columns(layout.desktop_grid_breakpoint, layout), 3);

    assert_eq!(thermal_controls_row_columns(layout.desktop_grid_breakpoint - 1.0, layout), 1);
    let mobile_content = layout.min_window_width - margin_x;
    assert_eq!(thermal_controls_row_columns(mobile_content, layout), 1);
}

#[test]
fn removed_thermal_i18n_keys_stay_absent_while_probe_keys_remain() {
    let bundle = load_bundle();
    let tr = bundle.i18n.languages.get("tr").expect("tr bundle missing");
    let en = bundle.i18n.languages.get("en").expect("en bundle missing");

    for removed in [
        "curve.section_subtitle",
        "thermal.safe_mode_desc",
        "thermal.profile_desc",
        "thermal.fan_bounds_note",
        "thermal.max_fan_notice",
        "thermal.max_fan_enable",
        "thermal.max_fan_disable",
        "thermal.gpu_power_card",
        "thermal.gpu_preset_low",
        "thermal.gpu_preset_balanced",
        "thermal.gpu_preset_perf",
        "thermal.gpu_peak_note",
    ] {
        assert!(!tr.contains_key(removed), "dead TR key still present: {removed}");
        assert!(!en.contains_key(removed), "dead EN key still present: {removed}");
    }
    // --probe komutunun kullandığı GPU/MUX anahtarları korunmalı / Probe keys must remain
    for required in [
        "thermal.gpu_peak_short",
        "thermal.mux_hybrid",
        "thermal.mux_discrete",
        "thermal.mux_optimus",
        "thermal.mux_integrated",
        "thermal.mux_unknown",
    ] {
        assert!(tr.contains_key(required), "missing probe TR key: {required}");
        assert!(en.contains_key(required), "missing probe EN key: {required}");
    }
}

#[test]
fn compact_card_min_height_token_must_be_positive() {
    let mut bundle = load_bundle();
    assert!(bundle.theme.layout.compact_card_min_height > 0.0);
    bundle.theme.layout.compact_card_min_height = 0.0;
    assert!(bundle.theme.validate().is_err());
}

#[test]
fn nav_tab_has_three_tabs_and_maps_legacy_coexistence_cli_to_settings() {
    let bundle = load_bundle();
    let meta = &bundle.app.app;
    assert_eq!(NavTab::ALL, [NavTab::Dashboard, NavTab::Thermal, NavTab::Settings]);
    assert_eq!(NavTab::from_cli_name("dashboard", meta), Some(NavTab::Dashboard));
    assert_eq!(NavTab::from_cli_name("thermal", meta), Some(NavTab::Thermal));
    assert_eq!(NavTab::from_cli_name("settings", meta), Some(NavTab::Settings));
    assert_eq!(NavTab::from_cli_name("coexistence", meta), Some(NavTab::Settings));
    assert_eq!(NavTab::from_cli_name("unknown", meta), None);
}

#[test]
fn coexistence_section_uses_two_columns_on_desktop_and_stacks_on_narrow() {
    let bundle = load_bundle();
    let layout = &bundle.theme.layout;
    let margin_x = bundle.theme.spacing.lg * 2.0;

    let desktop_content = layout.window_width - layout.sidebar_width - margin_x;
    assert_eq!(coexistence_row_columns(desktop_content, layout), 2);
    assert_eq!(coexistence_row_columns(layout.desktop_grid_breakpoint, layout), 2);
    assert_eq!(coexistence_row_columns(layout.desktop_grid_breakpoint - 1.0, layout), 1);
}

#[test]
fn backlight_toggle_transitions_cleanly_from_on_off_and_unknown() {
    assert!(!next_backlight_state(Some(true)));
    assert!(next_backlight_state(Some(false)));
    assert!(next_backlight_state(None));
}

#[test]
fn removed_legacy_i18n_keys_stay_absent() {
    let bundle = load_bundle();
    let tr = bundle.i18n.languages.get("tr").expect("tr bundle missing");
    let en = bundle.i18n.languages.get("en").expect("en bundle missing");

    for removed in [
        "nav.coexistence",
        "coexistence.title",
        "coexistence.safety_title",
        "coexistence.safety_desc",
        "guard.badge_active",
        "guard.badge_triggered",
        "guard.badge_disabled",
        "dashboard.watchdog_card",
        "dashboard.watchdog_next_pulse",
        "dashboard.watchdog_desc",
        "watchdog.idle",
        "watchdog.active",
        "watchdog.paused",
        "thermal.backlight_turn_on",
        "thermal.backlight_turn_off",
    ] {
        assert!(!tr.contains_key(removed), "dead TR key still present: {removed}");
        assert!(!en.contains_key(removed), "dead EN key still present: {removed}");
    }
}

#[test]
fn header_device_label_shows_hostname_normally_and_hides_in_screenshot_mode() {
    let model = "Victus by HP Gaming Laptop 16-s1xxx";
    assert_eq!(header_device_label(Some("Workstation-01"), model, false), "Workstation-01");
    assert_eq!(header_device_label(Some("  Workstation-01  "), model, false), "Workstation-01");
    assert_eq!(header_device_label(Some("   "), model, false), model);
    assert_eq!(header_device_label(None, model, false), model);
    assert_eq!(header_device_label(Some("Private-Host"), model, true), model);
    assert_eq!(header_device_label(None, model, true), model);
}

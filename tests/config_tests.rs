use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigLoader, UserSettings};
use omen_rs::model::hardware::{SavedFanMode, ThermalProfile};

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
}

#[test]
fn loads_and_validates_default_config_bundle() {
    let bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config bundle should load");
    assert_eq!(bundle.app.app.target_board, "8C9C");
    assert_eq!(bundle.app.watchdog.keepalive_interval_secs, 45);
    assert_eq!(bundle.app.wmi.signature, vec![0x53, 0x45, 0x43, 0x55]);
    assert!(bundle.app.coexistence.ogh_passive_processes.iter().any(|p| p == "OmenCap"));
    assert!(!bundle.app.coexistence.ogh_processes.iter().any(|p| p == "OmenCap"));
    assert!(!bundle.app.defaults.safe_mode);
    assert!(!UserSettings::from_defaults(&bundle.app).safe_mode);
    assert!(bundle.app.defaults.auto_apply_on_startup);
    assert!(UserSettings::from_defaults(&bundle.app).auto_apply_on_startup);
}

#[test]
fn rejects_invalid_watchdog_interval() {
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config bundle should load");
    bundle.app.watchdog.keepalive_interval_secs = bundle.app.watchdog.ec_timeout_secs;
    assert!(bundle.app.validate().is_err());

    bundle.app.watchdog.keepalive_interval_secs = 0;
    assert!(bundle.app.validate().is_err());
}

#[test]
fn i18n_resolves_turkish_english_and_fallback() {
    let bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config bundle should load");
    assert_eq!(
        bundle.i18n.text("tr", "settings.safe_mode"),
        "Güvenli Mod (Salt Okunur)"
    );
    assert_eq!(
        bundle.i18n.text("en", "settings.safe_mode"),
        "Safe Mode (Read-Only)"
    );
    assert_eq!(
        bundle.i18n.text("de", "settings.safe_mode"),
        "Güvenli Mod (Salt Okunur)"
    );
    assert_eq!(bundle.i18n.text("tr", "missing.key"), "missing.key");
}

#[test]
fn theme_selects_palettes_aliases_cycling_and_rejects_bad_hex() {
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config bundle should load");
    assert_eq!(bundle.theme.default_theme, "omen_crimson");
    assert_eq!(bundle.theme.theme_order.len(), 5);
    assert_eq!(bundle.theme.resolve_name("dark"), "victus_midnight");
    assert_eq!(bundle.theme.resolve_name("light"), "daylight_light");
    assert_eq!(bundle.theme.palette_for("dark").background, "#0E1117");
    assert_eq!(bundle.theme.palette_for("light").background, "#F5F7FA");
    assert_eq!(bundle.theme.palette_for("omen_crimson").background, "#0B0A0F");
    assert!(bundle.theme.is_dark("omen_crimson"));
    assert!(!bundle.theme.is_dark("light"));

    let mut cur = bundle.theme.default_theme.as_str();
    let expected = [
        "victus_midnight",
        "cyber_violet",
        "emerald_stealth",
        "daylight_light",
        "omen_crimson",
    ];
    for exp in expected {
        cur = bundle.theme.next_theme(cur);
        assert_eq!(cur, exp);
    }

    if let Some(p) = bundle.theme.themes.get_mut("omen_crimson") {
        p.primary = "not-a-color".to_string();
    }
    assert!(bundle.theme.validate().is_err());
}

#[test]
fn user_settings_persists_and_clamps_refresh_interval() {
    let bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config bundle should load");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_file = std::env::temp_dir().join(format!("omen_rs_settings_{nonce}.toml"));

    let settings = UserSettings {
        theme: "light".into(),
        safe_mode: false,
        refresh_ms: 50,
        language: "en".into(),
        confirm_ogh_override: true,
        close_to_tray: false,
        autostart_enabled: true,
        start_minimized: false,
        auto_apply_on_startup: true,
        saved_thermal_profile: ThermalProfile::Balanced,
        active_fan_profile_id: None,
        curve_chart_expanded: false,
        saved_fan_mode: SavedFanMode::Auto,
        fan_curve: bundle.app.fan_curve.default_curve(),
        saved_fan_profiles: Vec::new(),
        keyboard: Default::default(),
    };
    settings
        .save(&temp_file, &bundle.app)
        .expect("settings save should succeed");
    let loaded = UserSettings::load_or_default(&temp_file, &bundle.app)
        .expect("settings load should succeed");
    let _ = std::fs::remove_file(&temp_file);

    assert_eq!(loaded.theme, "light");
    assert!(!loaded.safe_mode);
    assert_eq!(loaded.refresh_ms, bundle.app.polling.min_refresh_ms);
    assert_eq!(loaded.language, "en");
}

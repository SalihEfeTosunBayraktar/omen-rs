use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::model::fan_curve::{
    FanCurveConfig, FanCurvePoint, FanCurvePresetId, FanCurveSensor, SavedFanProfile,
};
use omen_rs::service::fan_profile_store::{
    create_profile, delete_profile, find_profile, rename_profile, update_profile_curve,
    ProfileError,
};
use omen_rs::ui::state::UiState;

fn load_bundle() -> ConfigBundle {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut bundle = ConfigLoader::load_from_dir(&dir).expect("config should load");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle
}

fn temp_config_dir(tag: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("omen_rs_{tag}_{nonce}"));
    fs::create_dir_all(&dir).expect("temp config dir should create");
    dir
}

fn custom_curve(speed_offset: u8, hyst: u8, sensor: FanCurveSensor) -> FanCurveConfig {
    FanCurveConfig {
        points: vec![
            FanCurvePoint { temp_c: 40, speed_pct: 20 + speed_offset },
            FanCurvePoint { temp_c: 65, speed_pct: 55 + speed_offset },
            FanCurvePoint { temp_c: 85, speed_pct: 85 + speed_offset },
        ],
        hysteresis_c: hyst,
        sensor,
        preset: FanCurvePresetId::Custom,
    }
}

#[test]
fn create_validates_empty_duplicate_length_and_max_count() {
    let mut bounds = load_bundle().app.fan_curve;
    bounds.max_saved_profiles = 2;
    bounds.max_profile_name_len = 8;
    let curve = bounds.default_curve();
    let mut profiles: Vec<SavedFanProfile> = Vec::new();

    assert_eq!(create_profile(&mut profiles, "   ", &curve, &bounds), Err(ProfileError::EmptyName));
    assert_eq!(
        create_profile(&mut profiles, "ÇokUzunAd", &curve, &bounds),
        Err(ProfileError::NameTooLong { max: 8 })
    );

    let first = create_profile(&mut profiles, "  Özel Mod ", &curve, &bounds).expect("create first");
    assert_eq!(first.id, "ozel-mod");
    assert_eq!(first.name, "Özel Mod");

    assert_eq!(
        create_profile(&mut profiles, "özel mod", &curve, &bounds),
        Err(ProfileError::DuplicateName)
    );
    let second = create_profile(&mut profiles, "Gece", &curve, &bounds).expect("create second");
    assert_eq!(second.id, "gece");

    assert_eq!(
        create_profile(&mut profiles, "Oyun", &curve, &bounds),
        Err(ProfileError::MaxLimitReached { max: 2 })
    );
}

#[test]
fn update_sanitizes_curve_and_rejects_missing_id() {
    let bounds = load_bundle().app.fan_curve;
    let mut profiles = Vec::new();
    let p1 = create_profile(&mut profiles, "Gece", &bounds.default_curve(), &bounds).unwrap();

    // Güncelleme sıralanmamış eğriyi tekdüze temizler / Update sanitizes unsorted curve
    let messy = FanCurveConfig {
        points: vec![
            FanCurvePoint { temp_c: 80, speed_pct: 50 },
            FanCurvePoint { temp_c: 45, speed_pct: 70 },
        ],
        hysteresis_c: 5,
        sensor: FanCurveSensor::Gpu,
        preset: FanCurvePresetId::Custom,
    };
    update_profile_curve(&mut profiles, &p1.id, &messy, &bounds).expect("update p1");
    let updated = find_profile(&profiles, &p1.id).expect("find p1");
    assert_eq!(updated.curve.points[0].temp_c, 45);
    assert_eq!(updated.curve.points[1].speed_pct, 70);
    assert_eq!(
        update_profile_curve(&mut profiles, "missing", &messy, &bounds),
        Err(ProfileError::NotFound)
    );
}

#[test]
fn rename_and_delete_enforce_uniqueness_and_slugs() {
    let bounds = load_bundle().app.fan_curve;
    let mut profiles = Vec::new();
    let p1 = create_profile(&mut profiles, "Gece", &bounds.default_curve(), &bounds).unwrap();
    let p2 = create_profile(&mut profiles, "Oyun", &bounds.default_curve(), &bounds).unwrap();

    rename_profile(&mut profiles, &p1.id, "GECE", bounds.max_profile_name_len).expect("self case");
    assert_eq!(
        rename_profile(&mut profiles, &p1.id, "oyun", bounds.max_profile_name_len),
        Err(ProfileError::DuplicateName)
    );
    assert_eq!(
        rename_profile(&mut profiles, &p1.id, "   ", bounds.max_profile_name_len),
        Err(ProfileError::EmptyName)
    );
    rename_profile(&mut profiles, &p1.id, "Ders Modu", bounds.max_profile_name_len).expect("rename");
    assert_eq!(find_profile(&profiles, &p1.id).unwrap().name, "Ders Modu");

    // Eski adla yeni profil benzersiz id almalı / Reusing old name gets unique slug suffix
    let p3 = create_profile(&mut profiles, "Gece", &bounds.default_curve(), &bounds).unwrap();
    assert_eq!(p3.id, "gece-2");

    delete_profile(&mut profiles, &p2.id).expect("delete p2");
    assert!(find_profile(&profiles, &p2.id).is_none());
    assert_eq!(delete_profile(&mut profiles, &p2.id), Err(ProfileError::NotFound));
}

#[test]
fn user_settings_toml_round_trip_and_legacy_compatibility() {
    let bundle = load_bundle();
    let dir = temp_config_dir("profile_toml");
    let path = dir.join("user_settings.toml");

    // Eski sürüm user_settings.toml geriye dönük uyumlu yüklenir / Legacy TOML loads cleanly
    let legacy = "theme = \"dark\"\nsafe_mode = true\nrefresh_ms = 1000\nlanguage = \"tr\"\nconfirm_ogh_override = false\n";
    fs::write(&path, legacy).expect("write legacy");
    let mut settings = UserSettings::load_or_default(&path, &bundle.app).expect("load legacy");
    assert!(settings.saved_fan_profiles.is_empty());
    assert!(settings.active_fan_profile_id.is_none());

    let created = create_profile(
        &mut settings.saved_fan_profiles,
        "Sessiz Çalışma",
        &custom_curve(5, 4, FanCurveSensor::Cpu),
        &bundle.app.fan_curve,
    )
    .expect("create profile");
    settings.active_fan_profile_id = Some(created.id.clone());
    settings.save(&path, &bundle.app).expect("save with profiles");

    let mut reloaded = UserSettings::load_or_default(&path, &bundle.app).expect("reload");
    assert_eq!(reloaded.saved_fan_profiles, settings.saved_fan_profiles);
    assert_eq!(reloaded.active_fan_profile_id.as_deref(), Some(created.id.as_str()));

    reloaded.active_fan_profile_id = Some("non-existent".into());
    reloaded.normalize(&bundle.app);
    assert!(reloaded.active_fan_profile_id.is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ui_state_profile_create_select_and_update_round_trip() {
    let dir = temp_config_dir("profile_ui_select");
    let mut bundle = load_bundle();
    bundle.config_dir = dir.clone();
    let mut state = UiState::new(bundle);

    state.fan_curve = custom_curve(10, 5, FanCurveSensor::Gpu);
    let p1 = state.create_fan_profile("Gece Oyunu").expect("create p1");
    assert_eq!(state.active_fan_profile().map(|p| p.id.as_str()), Some(p1.id.as_str()));
    assert_eq!(state.feedback.as_ref().map(|f| f.message_key.as_str()), Some("profile.feedback_created"));

    state.fan_curve = custom_curve(0, 2, FanCurveSensor::Cpu);
    state.create_fan_profile("Sessiz Ders").expect("create p2");
    state.select_fan_profile(&p1.id).expect("select p1");
    assert_eq!(state.fan_curve.sensor, FanCurveSensor::Gpu);
    assert_eq!(state.fan_curve.hysteresis_c, 5);
    assert_eq!(state.fan_curve.points[0].speed_pct, 30);

    state.fan_curve.hysteresis_c = 6;
    state.auto_save_fan_curve(true).expect("auto-save updates active p1");
    assert_eq!(state.active_fan_profile().unwrap().curve.hysteresis_c, 6);

    // Yerleşik ön ayar seçimi özel profil seçimini temizler / Built-in preset clears active custom id
    state.select_curve_preset(FanCurvePresetId::Quiet);
    assert!(state.active_fan_profile().is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ui_state_profile_rename_settings_preserve_and_delete() {
    let dir = temp_config_dir("profile_ui_delete");
    let mut bundle = load_bundle();
    bundle.config_dir = dir.clone();
    let mut state = UiState::new(bundle);

    let p1 = state.create_fan_profile("Gece Oyunu").expect("create p1");
    let p2 = state.create_fan_profile("Sessiz Ders").expect("create p2");
    state.select_fan_profile(&p1.id).expect("select p1");
    state.rename_fan_profile(&p1.id, "Gece Turbo").expect("rename p1");

    state.draft_settings.language = "en".into();
    state.save_draft_settings().expect("save settings");
    assert_eq!(state.saved_fan_profiles().len(), 2);
    assert_eq!(state.active_fan_profile().unwrap().name, "Gece Turbo");

    state.delete_fan_profile(&p1.id).expect("delete p1");
    assert!(state.active_fan_profile().is_none());
    let reloaded = UserSettings::load_or_default(&state.bundle.user_settings_path(), &state.bundle.app)
        .expect("reload settings");
    assert_eq!(reloaded.saved_fan_profiles.len(), 1);
    assert_eq!(reloaded.saved_fan_profiles[0].id, p2.id);

    assert!(state.create_fan_profile("sessiz ders").is_err());
    assert_eq!(state.feedback.as_ref().map(|f| f.message_key.as_str()), Some("profile.err_duplicate_name"));
    let _ = fs::remove_dir_all(&dir);
}

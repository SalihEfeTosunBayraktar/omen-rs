use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::hardware::task_scheduler::{
    decode_console_output, encode_utf16le_with_bom, is_access_denied_text,
};
use omen_rs::hardware::{
    build_autostart_command, build_boot_safe_task_xml, build_logon_task_xml, parse_command_line,
    xml_escape, MockAutostartStore,
};
use omen_rs::model::error::HardwareError;
use omen_rs::service::AutostartService;
use omen_rs::ui::state::UiState;
use omen_rs::ui::tray_bridge::should_start_hidden;

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
}

fn load_temp_bundle(tag: &str) -> (ConfigBundle, PathBuf) {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("omen_rs_autostart_{tag}_{nonce}"));
    fs::create_dir_all(&dir).expect("temp dir should create");
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config should load");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle.config_dir = dir.clone();
    (bundle, dir)
}

#[test]
fn build_autostart_command_handles_spaces_and_minimized_flag() {
    let simple = Path::new(r"C:\Tools\omen-rs.exe");
    let spaced = Path::new(r"C:\Program Files\Omen RS\omen-rs.exe");
    assert_eq!(build_autostart_command(simple, true, "--minimized"), r#""C:\Tools\omen-rs.exe" --minimized"#);
    assert_eq!(build_autostart_command(simple, false, "--minimized"), r#""C:\Tools\omen-rs.exe""#);
    assert_eq!(build_autostart_command(spaced, true, "--minimized"), r#""C:\Program Files\Omen RS\omen-rs.exe" --minimized"#);
    assert_eq!(build_autostart_command(spaced, false, "--minimized"), r#""C:\Program Files\Omen RS\omen-rs.exe""#);
    assert_eq!(build_autostart_command(spaced, true, "  "), r#""C:\Program Files\Omen RS\omen-rs.exe""#);
}

#[test]
fn task_scheduler_xml_builders_escape_and_embed_highest_and_boot_safe() {
    let exe = Path::new(r"C:\Users\A&B <Dev>\Omen's RS\omen-rs.exe");
    let dir = Path::new(r"C:\Users\A&B <Dev>\Omen's RS");
    assert_eq!(xml_escape("a&b<c>\"'"), "a&amp;b&lt;c&gt;&quot;&apos;");

    let logon = build_logon_task_xml(exe, "--minimized", Some(dir));
    assert!(logon.contains("<LogonTrigger><Enabled>true</Enabled></LogonTrigger>"));
    assert!(logon.contains("<RunLevel>HighestAvailable</RunLevel>"));
    assert!(logon.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    assert!(logon.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
    assert!(logon.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    assert!(logon.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
    assert!(logon.contains("A&amp;B &lt;Dev&gt;\\Omen&apos;s RS\\omen-rs.exe"));
    assert!(logon.contains("<Arguments>--minimized</Arguments>"));
    assert!(logon.contains("<WorkingDirectory>C:\\Users\\A&amp;B &lt;Dev&gt;\\Omen&apos;s RS</WorkingDirectory>"));

    let boot = build_boot_safe_task_xml(exe, "--apply-boot-safe", Some(dir));
    assert!(boot.contains("<BootTrigger><Enabled>true</Enabled></BootTrigger>"));
    assert!(boot.contains("<UserId>S-1-5-18</UserId>"));
    assert!(boot.contains("<RunLevel>HighestAvailable</RunLevel>"));
    assert!(boot.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    assert!(boot.contains("<Arguments>--apply-boot-safe</Arguments>"));

    let (parsed_exe, parsed_args) =
        parse_command_line(r#""C:\Program Files\Omen RS\omen-rs.exe" --minimized"#).expect("parses");
    assert_eq!(parsed_exe, PathBuf::from(r"C:\Program Files\Omen RS\omen-rs.exe"));
    assert_eq!(parsed_args, "--minimized");
    assert!(parse_command_line("   ").is_err());
    assert!(parse_command_line("\"unterminated").is_err());
    assert!(is_access_denied_text("ERROR: Access is denied."));
    assert!(is_access_denied_text("HATA: Erişim engellendi."));
    assert!(is_access_denied_text("ERİŞİM ENGELLENDİ"));
    assert!(!is_access_denied_text("ERROR: The system cannot find the file specified."));
}

fn decode_utf16le_with_bom(bytes: &[u8]) -> String {
    assert!(bytes.starts_with(&[0xFF, 0xFE]), "UTF-16LE BOM missing");
    assert_eq!(bytes.len() % 2, 0, "UTF-16LE byte length must be even");
    let (pairs, rem) = bytes[2..].as_chunks::<2>();
    assert!(rem.is_empty(), "UTF-16LE byte length must be even");
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    String::from_utf16(&units).expect("valid UTF-16LE payload")
}

fn assert_task_xsd_order(xml: &str) {
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-16\"?>"));
    let sections = [
        "<RegistrationInfo>",
        "<Triggers>",
        "<Principals>",
        "<Settings>",
        "<Actions Context=\"Author\">",
    ];
    let mut prev_pos = 0;
    for tag in sections {
        let pos = xml.find(tag).unwrap_or_else(|| panic!("missing section {tag}"));
        assert!(pos >= prev_pos, "section {tag} out of Task Scheduler 1.2 XSD order");
        prev_pos = pos;
    }
}

#[test]
fn task_scheduler_xml_utf16le_bom_roundtrip_and_xsd_order() {
    assert_eq!(encode_utf16le_with_bom(""), vec![0xFF, 0xFE]);

    let tr_exe = Path::new(r"C:\Users\TestUser_şğüöçıİ\Omen RS\omen-rs.exe");
    let tr_dir = Path::new(r"C:\Users\TestUser_şğüöçıİ\Omen RS");
    let logon = build_logon_task_xml(tr_exe, "--minimized", Some(tr_dir));
    let boot = build_boot_safe_task_xml(tr_exe, "--apply-boot-safe", Some(tr_dir));

    assert_task_xsd_order(&logon);
    assert_task_xsd_order(&boot);
    assert!(logon.find("<LogonType>").expect("logon type") < logon.find("<RunLevel>").expect("run level"));
    assert!(boot.find("<UserId>").expect("user id") < boot.find("<RunLevel>").expect("run level"));

    let logon_bytes = encode_utf16le_with_bom(&logon);
    let boot_bytes = encode_utf16le_with_bom(&boot);
    assert_eq!(decode_utf16le_with_bom(&logon_bytes), logon);
    assert_eq!(decode_utf16le_with_bom(&boot_bytes), boot);
    assert!(decode_utf16le_with_bom(&logon_bytes).contains("TestUser_şğüöçıİ"));
}

#[test]
fn decode_console_output_handles_utf8_and_non_utf8_oem_bytes() {
    assert_eq!(decode_console_output(b""), "");
    assert_eq!(
        decode_console_output("HATA: Görev XML'si yanlış oluşturulmuş.".as_bytes()),
        "HATA: Görev XML'si yanlış oluşturulmuş."
    );

    // OEM CP857/CP437 0x94 ('ö'), 0x81 ('ü'), 0x87 ('ç') UTF-8 olmayan baytlar / Non-UTF-8 OEM bytes
    let oem_sample = b"ERROR: G\x94rev \x81\x87";
    let decoded = decode_console_output(oem_sample);
    assert!(decoded.starts_with("ERROR: G"));
    #[cfg(windows)]
    {
        assert!(!decoded.contains('\u{FFFD}'), "OEM output should decode without replacement chars: {decoded}");
        assert!(decoded.contains("rev "));
    }
}

#[test]
fn autostart_config_loads_from_app_toml_and_validates() {
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config should load");
    let cfg = &bundle.app.autostart;
    assert_eq!(cfg.registry_run_subkey, r"Software\Microsoft\Windows\CurrentVersion\Run");
    assert_eq!(cfg.value_name, "OmenRS");
    assert_eq!(cfg.minimized_arg, "--minimized");
    assert_eq!(cfg.task_name, "OmenRS_Autostart");
    assert_eq!(cfg.boot_task_name, "OmenRS_BootSafe");
    assert_eq!(cfg.boot_safe_arg, "--apply-boot-safe");
    assert_eq!(cfg.schtasks_exe, "schtasks.exe");
    assert_eq!(bundle.app.app.cli_minimized_flag, "--minimized");
    assert_eq!(bundle.app.app.cli_show_flag, "--show");
    assert_eq!(bundle.app.app.cli_boot_safe_flag, "--apply-boot-safe");
    assert!(!bundle.app.defaults.autostart_enabled);
    assert!(bundle.app.defaults.start_minimized);

    bundle.app.autostart.task_name = "  ".into();
    assert!(bundle.app.validate().is_err());
    bundle.app.autostart.task_name = "Omen\0RS".into();
    assert!(bundle.app.validate().is_err());
}

#[test]
fn user_settings_legacy_toml_backcompat_and_autostart_roundtrip() {
    let (bundle, dir) = load_temp_bundle("backcompat");
    let legacy_path = dir.join("legacy_settings.toml");
    let legacy_toml =
        "theme = \"dark\"\nsafe_mode = true\nrefresh_ms = 1000\nlanguage = \"tr\"\nconfirm_ogh_override = false\n";
    fs::write(&legacy_path, legacy_toml).expect("legacy toml write should succeed");

    let loaded = UserSettings::load_or_default(&legacy_path, &bundle.app).expect("legacy load");
    assert!(!loaded.autostart_enabled);
    assert!(loaded.start_minimized);

    let rt_path = dir.join("roundtrip_settings.toml");
    let mut custom = UserSettings::from_defaults(&bundle.app);
    custom.autostart_enabled = true;
    custom.start_minimized = false;
    custom.save(&rt_path, &bundle.app).expect("save should succeed");

    let reloaded = UserSettings::load_or_default(&rt_path, &bundle.app).expect("reload");
    assert!(reloaded.autostart_enabled);
    assert!(!reloaded.start_minimized);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ui_state_startup_sync_is_readonly_and_enable_disable_toggles_store() {
    let (bundle, dir) = load_temp_bundle("toggle");
    let store = MockAutostartStore::new();
    let exe = PathBuf::from(r"C:\Program Files\Omen RS\omen-rs.exe");
    let service = AutostartService::new(Box::new(store.clone()), bundle.app.autostart.clone(), exe);
    let mut state = UiState::new(bundle);

    // Açılış senkronizasyonu salt okunurdur / Startup sync never writes to registry
    state.sync_autostart_from_service(&service);
    assert!(!state.bundle.user_settings.autostart_enabled);
    assert_eq!(store.read_count(), 1);
    assert_eq!(store.write_count(), 0);
    assert_eq!(store.delete_count(), 0);

    state.set_autostart_enabled(true, Some(&service)).expect("enable should succeed");
    assert!(state.bundle.user_settings.autostart_enabled);
    assert_eq!(store.stored_command().as_deref(), Some(r#""C:\Program Files\Omen RS\omen-rs.exe" --minimized"#));
    assert_eq!(state.settings_feedback.as_ref().map(|f| f.message_key.as_str()), Some("settings.autostart_enabled_ok"));

    state.set_autostart_enabled(false, Some(&service)).expect("disable should succeed");
    assert!(!state.bundle.user_settings.autostart_enabled);
    assert!(store.stored_command().is_none());
    assert_eq!(store.delete_count(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ui_state_minimized_toggle_and_reset_sync_registry_correctly() {
    let (bundle, dir) = load_temp_bundle("min_reset");
    let store = MockAutostartStore::new();
    let exe = PathBuf::from(r"C:\Program Files\Omen RS\omen-rs.exe");
    let service = AutostartService::new(Box::new(store.clone()), bundle.app.autostart.clone(), exe);
    let mut state = UiState::new(bundle);

    // Kapalıyken start_minimized değişimi kayıt defterine dokunmaz / Disabled skips registry write
    state.set_start_minimized(false, Some(&service)).expect("pref save ok");
    assert_eq!(store.write_count(), 0);
    assert!(!state.bundle.user_settings.start_minimized);

    // Açılınca ve start_minimized değişince komut satırı güncellenir / Rewrites when enabled
    state.set_autostart_enabled(true, Some(&service)).expect("enable ok");
    assert_eq!(store.stored_command().as_deref(), Some(r#""C:\Program Files\Omen RS\omen-rs.exe""#));
    state.set_start_minimized(true, Some(&service)).expect("minimized true ok");
    assert_eq!(store.stored_command().as_deref(), Some(r#""C:\Program Files\Omen RS\omen-rs.exe" --minimized"#));

    // Varsayılana sıfırlama etkin kaydı temizler / Reset clears enabled registry entry
    state.reset_settings_with_autostart(Some(&service)).expect("reset ok");
    assert!(!state.bundle.user_settings.autostart_enabled);
    assert!(state.bundle.user_settings.start_minimized);
    assert!(store.stored_command().is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ui_state_surfaces_error_and_preserves_state_when_store_fails() {
    let (bundle, dir) = load_temp_bundle("error");
    let store = MockAutostartStore::new();
    store.set_write_error(Some(HardwareError::AccessDenied("policy blocked".into())));
    let exe = PathBuf::from(r"C:\Apps\omen-rs.exe");
    let service = AutostartService::new(Box::new(store.clone()), bundle.app.autostart.clone(), exe);
    let mut state = UiState::new(bundle);

    let err = state.set_autostart_enabled(true, Some(&service)).expect_err("must fail");
    assert!(err.contains("policy blocked"));
    assert!(!state.bundle.user_settings.autostart_enabled);
    assert!(!state.draft_settings.autostart_enabled);
    let fb = state.settings_feedback.as_ref().expect("feedback should be set");
    assert!(fb.is_error);
    assert_eq!(fb.message_key, "settings.autostart_failed");

    // Kapatma hatası da güvenli raporlanmalı / Delete error preserves enabled state
    store.set_write_error(None);
    state.set_autostart_enabled(true, Some(&service)).expect("enable ok");
    store.set_delete_error(Some(HardwareError::Transport("registry locked".into())));
    assert!(state.set_autostart_enabled(false, Some(&service)).is_err());
    assert!(state.bundle.user_settings.autostart_enabled);
    assert!(state.settings_feedback.as_ref().is_some_and(|f| f.is_error));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn minimized_launch_requires_registered_tray_and_non_screenshot_mode() {
    assert!(should_start_hidden(true, false, true));
    assert!(!should_start_hidden(true, true, true));
    assert!(!should_start_hidden(true, false, false));
    assert!(!should_start_hidden(false, false, true));
}

#[test]
fn i18n_autostart_keys_have_tr_en_parity_and_zero_emojis() {
    let raw = fs::read_to_string(config_dir().join("i18n.json")).expect("i18n.json should read");
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
    let tr = parsed["languages"]["tr"].as_object().expect("tr map");
    let en = parsed["languages"]["en"].as_object().expect("en map");
    let tr_keys: BTreeSet<&str> = tr.keys().map(String::as_str).collect();
    let en_keys: BTreeSet<&str> = en.keys().map(String::as_str).collect();
    assert_eq!(tr_keys, en_keys);

    let required = [
        "cli.usage_minimized", "cli.usage_show", "cli.usage_boot_safe",
        "settings.autostart_enabled", "settings.autostart_enabled_tooltip",
        "settings.start_minimized", "settings.start_minimized_tooltip",
        "settings.auto_apply_on_startup", "settings.auto_apply_on_startup_tooltip",
        "settings.autostart_enabled_ok", "settings.autostart_disabled_ok",
        "settings.autostart_updated_ok", "settings.autostart_failed", "feedback.startup_applied",
    ];
    for key in required {
        assert!(tr.contains_key(key), "missing TR key {key}");
        assert!(en.contains_key(key), "missing EN key {key}");
    }
    for (lang, map) in [("tr", tr), ("en", en)] {
        for (k, v) in map {
            let text = v.as_str().expect("string value");
            assert!(!text.chars().any(is_emoji), "emoji in {lang}.{k}: {text}");
        }
    }
}

fn is_emoji(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1F300..=0x1FAFF | 0x2600..=0x27BF | 0xFE0E..=0xFE0F | 0x200D
    )
}

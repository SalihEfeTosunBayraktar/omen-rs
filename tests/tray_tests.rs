use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::model::hardware::{FanMode, ThermalProfile};
use omen_rs::model::telemetry::{
    CoexistenceProcess, CoexistenceStats, CpuTelemetry, GpuTelemetry, MemoryTelemetry,
    MonitorSnapshot, PowerSource, PowerTelemetry, SystemTelemetry,
};
use omen_rs::model::watchdog::{ThermalGuardStatus, WatchdogState};
use omen_rs::ui::hide_settle::HIDE_SETTLE_MS;
use omen_rs::ui::state::{
    FeedbackOrigin, NavTab, UiState, WorkerCommand, WorkerEvent, WorkerHandle, WorkerSnapshot,
};
use omen_rs::ui::tray::{
    encode_tooltip_utf16, format_tray_tooltip, route_tray_event, TrayEvent, TrayLabels,
    MAX_TOOLTIP_UTF16_CHARS, TOOLTIP_BUFFER_LEN,
};
use omen_rs::ui::tray_bridge::TrayBridge;
use omen_rs::ui::tray_icon::{build_tray_icon_rgba, TRAY_ICON_SIZE};
#[cfg(windows)]
use omen_rs::ui::tray_icon::TrayHicon;
use omen_rs::ui::tray_tooltip::{
    should_flush_hidden_ui_spin, WorkerHiddenState, HIDDEN_UI_SPIN_MAX_GAP_MS,
    HIDDEN_UI_SPIN_THRESHOLD_MS,
};

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
}

fn load_bundle() -> ConfigBundle {
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config should load");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    bundle
}

fn sample_gpu(gpu_temp: Option<u32>) -> Option<GpuTelemetry> {
    gpu_temp.map(|t| GpuTelemetry {
        name: "RTX 4060".into(),
        temp_celsius: Some(t),
        utilization_percent: Some(40),
        power_watts: Some(45.0),
        vram_used_mb: Some(2048.0),
        vram_total_mb: Some(8192.0),
        graphics_clock_mhz: Some(1800),
    })
}

fn sample_snapshot(cpu_temp: Option<f32>, gpu_temp: Option<u32>, ogh_conflict: bool) -> WorkerSnapshot {
    let processes = if ogh_conflict {
        vec![CoexistenceProcess {
            pid: 4242,
            name: "OmenCommandCenterBackground.exe".into(),
            working_set_mb: 180.0,
            is_conflict: true,
        }]
    } else {
        Vec::new()
    };
    let monitor = MonitorSnapshot {
        telemetry: SystemTelemetry {
            hostname: "VICTUS-TRAY-TEST".into(),
            os_version: "Windows 11".into(),
            cpu: CpuTelemetry { brand: "Ryzen 7".into(), usage_percent: 20.0, temp_celsius: cpu_temp },
            memory: MemoryTelemetry { used_mb: 6000.0, total_mb: 16000.0 },
            gpu: sample_gpu(gpu_temp),
            power: PowerTelemetry { source: PowerSource::Ac, battery_percent: Some(100) },
        },
        hardware: None,
        hardware_error: None,
        coexistence: CoexistenceStats { processes, total_ram_mb: if ogh_conflict { 180.0 } else { 0.0 }, conflict_detected: ogh_conflict },
        watchdog_state: WatchdogState::Idle,
        thermal_guard_status: ThermalGuardStatus::Monitoring,
    };
    WorkerSnapshot { monitor, history: Vec::new(), self_ram_mb: 14.0, active_fan_mode: FanMode::Auto, elevated: true }
}

#[test]
fn tray_icon_rgba_and_hicon_lifecycle_succeed() {
    let bundle = load_bundle();
    let (rgba, width, height) = build_tray_icon_rgba(&bundle.theme);
    assert_eq!(width, TRAY_ICON_SIZE);
    assert_eq!(height, TRAY_ICON_SIZE);
    assert_eq!(rgba.len(), (width * height * 4) as usize);
    let (pixels, _) = rgba.as_chunks::<4>();
    assert!(pixels.iter().any(|px| px[3] == 255));
    assert!(pixels.iter().any(|px| px[3] == 0));
    // Tüm görünür pikseller düz beyaz, saydam pikseller sıfır olmalı / Flat pure white on transparent
    assert!(pixels.iter().all(|px| {
        if px[3] == 0 {
            *px == [0, 0, 0, 0]
        } else {
            px[0] == 255 && px[1] == 255 && px[2] == 255
        }
    }));
    let at = |x: u32, y: u32| -> [u8; 4] { pixels[(y * width + x) as usize] };
    // Köşeler tamamen saydam olmalı / Corners must be 100% transparent
    assert_eq!(at(0, 0), [0, 0, 0, 0]);
    assert_eq!(at(width - 1, 0), [0, 0, 0, 0]);
    assert_eq!(at(0, height - 1), [0, 0, 0, 0]);
    assert_eq!(at(width - 1, height - 1), [0, 0, 0, 0]);
    // Elmas kenarı ve V ucu tam opak beyaz, V içi boşluk saydam olmalı / Diamond + V opaque, hollow inside
    assert_eq!(at(width / 2, (height as f32 * 0.08) as u32), [255, 255, 255, 255]);
    assert_eq!(at(width / 2, (height as f32 * 0.66) as u32), [255, 255, 255, 255]);
    assert_eq!(at(width / 2, (height as f32 * 0.40) as u32)[3], 0);

    #[cfg(windows)]
    {
        let hicon = TrayHicon::from_rgba(&rgba, width, height).expect("HICON creation should succeed");
        assert!(hicon.is_valid());
        drop(hicon);

        let from_theme = TrayHicon::from_theme(&bundle.theme).expect("theme HICON should succeed");
        assert!(from_theme.is_valid());
        assert!(TrayHicon::from_rgba(&[0u8; 4], 0, 32).is_err());
        assert!(TrayHicon::from_rgba(&[0u8; 4], 32, 32).is_err());
    }
}

#[test]
fn tooltip_formatting_and_utf16_truncation_are_safe() {
    let mut state = UiState::new(load_bundle());
    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_snapshot(Some(56.2), Some(54), false))));
    let tr_tip = format_tray_tooltip(&state);
    assert_eq!(tr_tip, "Omen-RS · CPU 56°C · GPU 54°C · BIOS Otomatik");

    state.set_language("en");
    state.active_fan_mode = FanMode::MaxFan;
    let en_tip = format_tray_tooltip(&state);
    assert_eq!(en_tip, "Omen-RS · CPU 56°C · GPU 54°C · Max Fan");

    // Türkçe çok baytlı ve 127 UTF-16 sınırını aşan metin / Long Turkish multi-byte truncation
    let long_tr = "ĞÜŞİÖÇğüşiöç·° ".repeat(20);
    let encoded = encode_tooltip_utf16(&long_tr);
    assert_eq!(encoded.len(), TOOLTIP_BUFFER_LEN);
    assert_eq!(encoded[MAX_TOOLTIP_UTF16_CHARS], 0);
    let nul_pos = encoded.iter().position(|&c| c == 0).expect("must be NUL-terminated");
    assert_eq!(nul_pos, MAX_TOOLTIP_UTF16_CHARS);
    assert!(String::from_utf16(&encoded[..nul_pos]).is_ok());

    // 126 BMP + 2-birimlik surrogate karakteri bölünmeden durmalı / Never split surrogate pair
    let mut boundary = "A".repeat(MAX_TOOLTIP_UTF16_CHARS - 1);
    boundary.push('\u{10400}');
    let enc_boundary = encode_tooltip_utf16(&boundary);
    assert_eq!(enc_boundary[MAX_TOOLTIP_UTF16_CHARS - 1], 0);
    assert_eq!(enc_boundary[MAX_TOOLTIP_UTF16_CHARS], 0);
}

#[test]
fn close_to_tray_default_backcompat_and_persistence_roundtrip() {
    let bundle = load_bundle();
    assert!(bundle.app.defaults.close_to_tray);
    assert!(UserSettings::from_defaults(&bundle.app).close_to_tray);

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let legacy_path = std::env::temp_dir().join(format!("omen_rs_tray_legacy_{nonce}.toml"));
    let legacy_toml = "theme = \"dark\"\nsafe_mode = true\nrefresh_ms = 1000\nlanguage = \"tr\"\nconfirm_ogh_override = false\n";
    fs::write(&legacy_path, legacy_toml).expect("legacy toml write should succeed");
    let loaded_legacy = UserSettings::load_or_default(&legacy_path, &bundle.app).expect("legacy load");
    let _ = fs::remove_file(&legacy_path);
    assert!(loaded_legacy.close_to_tray);

    let roundtrip_path = std::env::temp_dir().join(format!("omen_rs_tray_rt_{nonce}.toml"));
    let mut custom = UserSettings::from_defaults(&bundle.app);
    custom.close_to_tray = false;
    custom.save(&roundtrip_path, &bundle.app).expect("save should succeed");
    let loaded = UserSettings::load_or_default(&roundtrip_path, &bundle.app).expect("load");
    let _ = fs::remove_file(&roundtrip_path);
    assert!(!loaded.close_to_tray);
}

#[test]
fn tray_routing_handles_explicit_show_hide_and_exit_events() {
    let mut state = UiState::new(load_bundle());
    let show = route_tray_event(&mut state, TrayEvent::ShowWindow);
    assert!(show.reveal_window && !show.hide_window && !show.request_exit);
    let hide = route_tray_event(&mut state, TrayEvent::HideWindow);
    assert!(hide.hide_window && !hide.reveal_window && !hide.request_exit);
    let exit = route_tray_event(&mut state, TrayEvent::Exit);
    assert!(exit.request_exit && !exit.reveal_window && !exit.hide_window);
}

#[test]
fn tray_routing_respects_safe_mode_elevation_and_ogh_confirm() {
    let mut state = UiState::new(load_bundle());

    // Güvenli mod etkinken yazma engellenip pencere gösterilmeli / Safe Mode blocks and reveals UI
    state.bundle.user_settings.safe_mode = true;
    let blocked = route_tray_event(&mut state, TrayEvent::SetMaxFan);
    assert!(blocked.worker_cmd.is_none() && blocked.reveal_window);
    assert_eq!(state.active_tab, NavTab::Main);
    assert_eq!(state.feedback.as_ref().map(|f| f.message_key.as_str()), Some("error.safe_mode_blocked"));

    // Yönetici yetkisi yokken engellenmeli / Non-admin blocks and reveals UI
    state.bundle.user_settings.safe_mode = false;
    state.elevated = false;
    let non_admin = route_tray_event(&mut state, TrayEvent::SetFanAuto);
    assert!(non_admin.worker_cmd.is_none() && non_admin.reveal_window);
    assert_eq!(state.feedback.as_ref().map(|f| f.message_key.as_str()), Some("error.access_denied"));
    assert_eq!(state.feedback.as_ref().map(|f| f.origin), Some(FeedbackOrigin::Elevation));

    // OGH çakışma onayı gerektiğinde pencere açılıp onay beklenmeli / OGH confirm reveals UI
    state.bundle.user_settings.confirm_ogh_override = true;
    state.ingest_event(WorkerEvent::Snapshot(Box::new(sample_snapshot(Some(60.0), Some(55), true))));
    let ogh_gated = route_tray_event(&mut state, TrayEvent::SetMaxFan);
    assert!(ogh_gated.worker_cmd.is_none() && ogh_gated.reveal_window);
    assert_eq!(state.pending_ogh_action, Some(WorkerCommand::SetMaxFan { enabled: true, restore_profile: None }));

    // Onay kapalıyken doğrudan komut üretilmeli / Direct dispatch when safe and confirmed
    state.bundle.user_settings.confirm_ogh_override = false;
    state.cancel_pending_ogh_action();
    let auto_cmd = route_tray_event(&mut state, TrayEvent::SetFanAuto);
    assert!(!auto_cmd.reveal_window);
    assert_eq!(auto_cmd.worker_cmd, Some(WorkerCommand::SetFanAuto { restore_profile: Some(ThermalProfile::Balanced) }));
    let max_cmd = route_tray_event(&mut state, TrayEvent::SetMaxFan);
    assert!(!max_cmd.reveal_window);
    assert_eq!(max_cmd.worker_cmd, Some(WorkerCommand::SetMaxFan { enabled: true, restore_profile: None }));
}

#[test]
fn i18n_has_full_tr_en_parity_and_zero_emojis() {
    let raw = fs::read_to_string(config_dir().join("i18n.json")).expect("i18n.json should read");
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid JSON");
    let tr = parsed["languages"]["tr"].as_object().expect("tr map");
    let en = parsed["languages"]["en"].as_object().expect("en map");
    let tr_keys: BTreeSet<&str> = tr.keys().map(String::as_str).collect();
    let en_keys: BTreeSet<&str> = en.keys().map(String::as_str).collect();
    assert_eq!(tr_keys, en_keys, "TR and EN i18n keys must match exactly");

    for (lang, map) in [("tr", tr), ("en", en)] {
        for (k, v) in map {
            let text = v.as_str().expect("string value");
            assert!(
                !text.chars().any(is_emoji_char),
                "Emoji found in i18n[{lang}][{k}]: {text}"
            );
        }
    }

    let mut state = UiState::new(load_bundle());
    let labels_tr = TrayLabels::from_state(&state);
    assert_eq!(labels_tr.toggle, "Göster / Gizle");
    assert_eq!(labels_tr.exit, "Çıkış");
    state.set_language("en");
    let labels_en = TrayLabels::from_state(&state);
    assert_eq!(labels_en.toggle, "Show / Hide");
    assert_eq!(labels_en.exit, "Exit");
}

fn is_emoji_char(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x1F300..=0x1FAFF | 0x2600..=0x27BF | 0xFE0E..=0xFE0F | 0x200D
    )
}

#[test]
fn should_flush_hidden_ui_spin_detects_busy_loop_and_ignores_idle_or_stale_gaps() {
    assert_eq!(HIDDEN_UI_SPIN_MAX_GAP_MS, 12_000);
    let tick = Duration::from_millis(1000);
    assert!(!should_flush_hidden_ui_spin(None, 500, tick));
    assert!(!should_flush_hidden_ui_spin(Some(100), 100, tick));
    assert!(!should_flush_hidden_ui_spin(Some(100), 100 + HIDDEN_UI_SPIN_THRESHOLD_MS - 1, tick));
    assert!(should_flush_hidden_ui_spin(Some(100), 100 + HIDDEN_UI_SPIN_THRESHOLD_MS, tick));
    assert!(should_flush_hidden_ui_spin(Some(100), 1080, tick));
    // Uzun yenileme aralıklarında (5s UI üst sınırı, 10s işçi üst sınırı) algılama çalışır / Long refresh intervals work
    assert!(should_flush_hidden_ui_spin(Some(100), 5000, Duration::from_millis(5_000)));
    assert!(should_flush_hidden_ui_spin(Some(100), 9900, Duration::from_millis(10_000)));
    // Çok uzun boşlukta sahte tetikleme olmaz / Stale gap beyond max is ignored
    let stale_gap = Duration::from_millis(HIDDEN_UI_SPIN_MAX_GAP_MS + 1);
    assert!(!should_flush_hidden_ui_spin(Some(100), 1500, stale_gap));

    // Görünür kare çağrısı durumu sıfırlar / Visible snapshot resets guard state cleanly
    let mut hidden_state = WorkerHiddenState::from_initial_hidden(false, None);
    hidden_state.on_visible_snapshot();
    assert!(!hidden_state.is_hidden());
}

#[test]
fn pending_hide_and_hidden_suppress_repaint_schedule_and_auto_hide() {
    let mut state = UiState::new(load_bundle());
    let ctx = egui::Context::default();
    let mut bridge = TrayBridge::new(&state, &ctx, false);
    let (cmd_tx, _cmd_rx) = mpsc::channel();
    let (_evt_tx, evt_rx) = mpsc::channel();
    let worker = WorkerHandle::from_channels(cmd_tx, evt_rx, Arc::new(AtomicBool::new(false)));

    assert!(!bridge.should_skip_repaint_schedule());
    let hide = route_tray_event(&mut state, TrayEvent::HideWindow);
    bridge.apply_dispatch(&ctx, &worker, &hide);
    assert!(bridge.is_pending_hide() && bridge.should_skip_repaint_schedule());

    // Aşama 1 bekleme sırasında pencere hala görünürdür: boş kare önlemek için handle_frame_lifecycle false döner / Keeps rendering during Phase 1 settle
    assert!(!bridge.handle_frame_lifecycle(&ctx, &mut state, &worker));
    assert!(bridge.is_pending_hide() && !bridge.is_hidden());

    // pending_hide ve hidden sırasında handle_flyout_auto_hide yeni gizleme/repaint tetiklemez / No-op while hiding
    bridge.handle_flyout_auto_hide(&ctx, &worker, false);
    assert!(bridge.is_pending_hide() && !bridge.is_hidden());

    let settled = Instant::now() + Duration::from_millis(HIDE_SETTLE_MS + 5);
    assert!(bridge.complete_pending_hide_at(&ctx, &worker, settled));
    assert!(bridge.is_hidden() && bridge.should_skip_repaint_schedule());
    assert!(bridge.handle_frame_lifecycle(&ctx, &mut state, &worker));
    bridge.handle_flyout_auto_hide(&ctx, &worker, false);
    assert!(bridge.is_hidden() && !bridge.is_pending_hide());
}

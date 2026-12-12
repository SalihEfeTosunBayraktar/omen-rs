use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use omen_rs::config::{ConfigBundle, ConfigLoader, ThemeConfig};
use omen_rs::ui::dashboard_view::{kpi_grid_columns, short_cpu_brand, short_gpu_name};
use omen_rs::ui::header::is_narrow_header;
use omen_rs::ui::icons::ALL_ICONS;
use omen_rs::ui::sidebar::{sidebar_tab_label, SELECTED_BG_ALPHA};
use omen_rs::ui::state::{NavTab, UiState};
use omen_rs::ui::theme_bridge::{
    blend_over, contrast_ratio, with_alpha, ThemeBridge, ALPHA_PILL_BG,
};
use omen_rs::ui::window_chrome::CLOSE_HOVER_BG_ALPHA;
use omen_rs::ui::window_icon::build_window_icon;

const MIN_WCAG_AA_CONTRAST: f64 = 4.5;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load_bundle() -> ConfigBundle {
    ConfigLoader::load_from_dir(&manifest_dir().join("config")).expect("config should load")
}

fn contains_emoji(text: &str) -> bool {
    text.chars().any(|ch| {
        let code = ch as u32;
        (0x1F300..=0x1FAFF).contains(&code)
            || (0x2600..=0x27BF).contains(&code)
            || code == 0xFE0F
    })
}

#[test]
fn svg_icons_have_accessibility_metadata_and_no_emojis() {
    let bundle = load_bundle();
    let icons_dir = manifest_dir().join("assets").join("icons");
    for &icon in ALL_ICONS {
        let path = icons_dir.join(icon.file_name());
        assert!(path.is_file(), "missing icon file: {}", path.display());
        let on_disk = fs::read_to_string(&path).expect("icon should read as utf-8");
        assert!(on_disk.contains("<svg"), "invalid svg root in {}", path.display());
        assert!(on_disk.contains("<title>"), "missing <title> in {}", path.display());
        assert!(
            on_disk.contains("aria-hidden=\"true\""),
            "missing aria-hidden in {}",
            path.display()
        );
        assert!(!contains_emoji(&on_disk), "emoji detected in {}", path.display());
        assert_eq!(on_disk.as_bytes(), icon.bytes());
        if let Some(key) = icon.a11y_key() {
            assert_ne!(bundle.i18n.text("tr", key), key, "missing tr key {key}");
            assert_ne!(bundle.i18n.text("en", key), key, "missing en key {key}");
        }
    }
}

#[test]
fn window_icon_generates_valid_rgba_buffer() {
    let bundle = load_bundle();
    let icon = build_window_icon(&bundle.theme);
    assert_eq!(icon.width, 64);
    assert_eq!(icon.height, 64);
    assert_eq!(icon.rgba.len(), 64 * 64 * 4);
    assert!(icon.rgba.iter().any(|&b| b > 0));
}

#[test]
fn full_wcag_aa_contrast_matrix_passes_for_all_five_themes_and_aliases() {
    let bundle = load_bundle();
    assert_eq!(bundle.theme.theme_order.len(), 5);
    for theme_name in &bundle.theme.theme_order {
        assert_theme_contrast_matrix(&bundle.theme, theme_name);
        let key = ThemeConfig::theme_i18n_key(theme_name);
        assert_ne!(bundle.i18n.text("tr", &key), key, "missing tr key {key}");
        assert_ne!(bundle.i18n.text("en", &key), key, "missing en key {key}");
    }
    for alias in ["dark", "light"] {
        assert_theme_contrast_matrix(&bundle.theme, alias);
    }
}

fn assert_theme_contrast_matrix(theme: &ThemeConfig, theme_name: &str) {
    let bridge = ThemeBridge::new(theme, theme_name);
    let visuals = bridge.build_visuals();
    assert_eq!(visuals.dark_mode, theme.is_dark(theme_name));
    assert_eq!(visuals.panel_fill, bridge.palette.background);

    let p = &bridge.palette;
    for surface in [p.background, p.surface, p.card] {
        assert_contrast(theme_name, "text_primary", p.text_primary, surface);
        assert_contrast(theme_name, "text_muted", p.text_muted, surface);
    }
    assert_semantic_contrasts(theme_name, p);
    assert_contrast(
        theme_name,
        "active_button",
        visuals.widgets.active.fg_stroke.color,
        visuals.widgets.active.bg_fill,
    );
    assert_contrast(theme_name, "strong_text_card", visuals.strong_text_color(), p.card);
    assert_contrast(theme_name, "strong_text_surface", visuals.strong_text_color(), p.surface);
    let sidebar_sel_bg = blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface);
    assert_contrast(theme_name, "sidebar_selected", p.primary, sidebar_sel_bg);
    let close_hover_bg = blend_over(with_alpha(p.danger, CLOSE_HOVER_BG_ALPHA), p.surface);
    assert_contrast(theme_name, "win_close_hover_icon", p.danger, close_hover_bg);
    assert_contrast(theme_name, "win_close_hover_text", p.text_primary, close_hover_bg);
}

fn assert_semantic_contrasts(theme_name: &str, p: &omen_rs::ui::theme_bridge::ResolvedPalette) {
    let semantics = [
        ("primary", p.primary),
        ("secondary", p.secondary),
        ("success", p.success),
        ("warning", p.warning),
        ("danger", p.danger),
        ("chart_cpu", p.chart_cpu),
        ("chart_gpu", p.chart_gpu),
        ("chart_fan", p.chart_fan),
    ];
    for (name, fg) in semantics {
        assert_contrast(theme_name, name, fg, p.card);
        let pill_card = blend_over(with_alpha(fg, ALPHA_PILL_BG), p.card);
        assert_contrast(theme_name, &format!("{name}_pill_card"), fg, pill_card);
        let pill_surf = blend_over(with_alpha(fg, ALPHA_PILL_BG), p.surface);
        assert_contrast(theme_name, &format!("{name}_pill_surface"), fg, pill_surf);
    }
}

fn assert_contrast(theme_name: &str, label: &str, fg: egui::Color32, bg: egui::Color32) {
    let ratio = contrast_ratio(fg, bg);
    assert!(
        ratio >= MIN_WCAG_AA_CONTRAST,
        "{theme_name} {label} contrast {ratio:.2} < {MIN_WCAG_AA_CONTRAST}"
    );
}

#[test]
fn i18n_catalog_has_full_tr_en_parity_and_no_emojis() {
    let bundle = load_bundle();
    let tr = bundle.i18n.languages.get("tr").expect("tr bundle missing");
    let en = bundle.i18n.languages.get("en").expect("en bundle missing");
    let tr_keys: BTreeSet<&String> = tr.keys().collect();
    let en_keys: BTreeSet<&String> = en.keys().collect();
    assert_eq!(tr_keys, en_keys, "tr and en i18n keys must match exactly");

    for (key, value) in tr {
        assert!(!value.trim().is_empty(), "empty tr value for {key}");
        assert!(!contains_emoji(value), "emoji in tr value for {key}");
    }
    for (key, value) in en {
        assert!(!value.trim().is_empty(), "empty en value for {key}");
        assert!(!contains_emoji(value), "emoji in en value for {key}");
    }
    // Kaldırılan gereksiz eğri/profil/başlık/altbaşlık anahtarları ölü bırakılmamalı / Removed keys stay absent
    for removed in [
        "curve.save_button",
        "curve.apply_button",
        "profile.update_button",
        "a11y.profile_update",
        "app.subtitle",
        "nav.power",
        "cli.ui_pending",
        "state.empty",
        "header.ogh_ram",
        "header.admin_badge",
        "header.standard_badge",
        "safe_mode.locked_short",
        "safe_mode.unlocked_short",
        "a11y.refresh_button",
        "dashboard.subtitle",
        "thermal.subtitle",
        "coexistence.subtitle",
        "settings.subtitle",
    ] {
        assert!(!tr.contains_key(removed), "dead TR key still present: {removed}");
        assert!(!en.contains_key(removed), "dead EN key still present: {removed}");
    }
    assert!(tr["settings.autostart_failed"].contains("Görev Zamanlayıcı"));
    assert!(en["settings.autostart_failed"].contains("Task Scheduler"));
}

#[test]
fn dashboard_kpi_grid_uses_four_columns_on_desktop_and_scales_down_cleanly() {
    let bundle = load_bundle();
    let layout = &bundle.theme.layout;
    let margin_x = bundle.theme.spacing.lg * 2.0;

    // Varsayılan 1120px pencerede kenar çubuğu sonrası ~864px içerik alanı 4 sütun / 4 cols on desktop
    let default_desktop_content = layout.window_width - layout.sidebar_width - margin_x;
    assert_eq!(kpi_grid_columns(default_desktop_content, layout), 4);
    assert_eq!(kpi_grid_columns(876.0, layout), 4);
    assert_eq!(kpi_grid_columns(layout.desktop_grid_breakpoint, layout), 4);

    // Tablet genişlikleri 2x2 ızgaraya düşer / Tablet widths fall back cleanly to 2x2
    let compact_desktop_with_sidebar = layout.wide_breakpoint - layout.sidebar_width - margin_x;
    assert_eq!(kpi_grid_columns(compact_desktop_with_sidebar, layout), 2);
    assert_eq!(kpi_grid_columns(600.0, layout), 2);
    assert_eq!(kpi_grid_columns(layout.tablet_grid_breakpoint, layout), 2);

    // 480px dar pencerede içerik alanı 1x4 tek sütun / Narrow 480px mobile window falls back to 1x4
    let min_mobile_content = layout.min_window_width - margin_x;
    assert_eq!(kpi_grid_columns(min_mobile_content, layout), 1);
    assert_eq!(kpi_grid_columns(320.0, layout), 1);
}

#[test]
fn compact_header_breakpoint_triggers_narrow_layout_for_small_windows() {
    let bundle = load_bundle();
    let layout = &bundle.theme.layout;
    assert!(is_narrow_header(480.0, layout));
    assert!(is_narrow_header(599.0, layout));
    assert!(!is_narrow_header(600.0, layout));
    assert!(!is_narrow_header(1120.0, layout));
}

#[test]
fn dashboard_hardware_label_normalizers_handle_happy_path_and_edge_cases() {
    assert_eq!(
        short_cpu_brand("AMD Ryzen 7 8845HS w/ Radeon 780M Graphics"),
        "AMD Ryzen 7 8845HS"
    );
    assert_eq!(
        short_cpu_brand("AMD Ryzen 5 7640HS with Radeon 760M"),
        "AMD Ryzen 5 7640HS"
    );
    assert_eq!(short_cpu_brand("  Intel Core i7-13700H  "), "Intel Core i7-13700H");
    assert_eq!(short_cpu_brand(""), "");
    let long_cpu = "Extremely Long Custom Workstation Processor Name Series 9999X Extreme Edition";
    assert_eq!(short_cpu_brand(long_cpu), long_cpu);

    assert_eq!(short_gpu_name("NVIDIA GeForce RTX 4070 Laptop GPU"), "RTX 4070");
    assert_eq!(short_gpu_name("AMD Radeon RX 7700S Graphics"), "RX 7700S");
    assert_eq!(short_gpu_name("Intel Arc A370M"), "Intel Arc A370M");
    assert_eq!(short_gpu_name(""), "");
    let long_gpu = "Custom Discrete Accelerator Card Model 9000 Ultra Pro Max Edition";
    assert_eq!(short_gpu_name(long_gpu), long_gpu);
}

#[test]
fn theme_layout_validation_rejects_invalid_breakpoints() {
    let mut bundle = load_bundle();
    bundle.theme.layout.compact_header_breakpoint = 0.0;
    assert!(bundle.theme.validate().is_err());

    let mut bundle = load_bundle();
    bundle.theme.layout.tablet_grid_breakpoint = 0.0;
    assert!(bundle.theme.validate().is_err());

    let mut bundle = load_bundle();
    bundle.theme.layout.desktop_grid_breakpoint = bundle.theme.layout.tablet_grid_breakpoint;
    assert!(bundle.theme.validate().is_err());
}

#[test]
fn sidebar_tab_labels_render_clean_localized_names_without_shortcut_numbers() {
    let mut state = UiState::new(load_bundle());
    state.set_language("tr");
    let tr_labels: Vec<String> =
        NavTab::ALL.iter().map(|&tab| sidebar_tab_label(&state, tab).to_string()).collect();
    assert_eq!(tr_labels, vec!["Genel Bakış", "Fan ve Termal", "Ayarlar"]);

    state.set_language("en");
    let en_labels: Vec<String> =
        NavTab::ALL.iter().map(|&tab| sidebar_tab_label(&state, tab).to_string()).collect();
    assert_eq!(en_labels, vec!["Overview", "Fans & Thermal", "Settings"]);

    for label in tr_labels.into_iter().chain(en_labels) {
        assert!(!label.chars().any(|c| c.is_ascii_digit()), "unexpected digit in sidebar label: {label}");
        assert!(!label.contains('(') && !label.contains(')'), "unexpected parens in sidebar label: {label}");
    }
}

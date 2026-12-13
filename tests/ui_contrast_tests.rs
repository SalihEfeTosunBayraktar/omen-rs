use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use omen_rs::config::{ConfigBundle, ConfigLoader, ThemeConfig};
use omen_rs::ui::icons::ALL_ICONS;
use omen_rs::ui::theme_bridge::{
    blend_over, contrast_ratio, with_alpha, ThemeBridge, ALPHA_PILL_BG, DANGER_HOVER_BG_ALPHA,
    SELECTED_BG_ALPHA,
};
use omen_rs::ui::widgets::{toggle_thumb_color, toggle_track_color};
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
fn svg_icons_have_accessibility_metadata_no_emojis_and_no_orphans() {
    let bundle = load_bundle();
    let icons_dir = manifest_dir().join("assets").join("icons");
    let mut registered = BTreeSet::new();
    for &icon in ALL_ICONS {
        registered.insert(icon.file_name().to_string());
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
    let on_disk_files: BTreeSet<String> = fs::read_dir(&icons_dir)
        .expect("icons dir should read")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".svg"))
        .collect();
    assert_eq!(on_disk_files, registered, "orphan or missing SVG files in assets/icons/");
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
    let seg_sel_bg = blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface);
    assert_contrast(theme_name, "segment_selected_text", p.text_primary, seg_sel_bg);
    assert_contrast(theme_name, "segment_selected_icon", p.primary, seg_sel_bg);
    let danger_hover_bg = blend_over(with_alpha(p.danger, DANGER_HOVER_BG_ALPHA), p.surface);
    assert_contrast(theme_name, "exit_hover_icon", p.danger, danger_hover_bg);
    assert_contrast(theme_name, "exit_hover_text", p.text_primary, danger_hover_bg);

    // Anahtar düğme/yol kontrastı (açık ve kapalı durum) / Toggle switch thumb vs track contrast
    assert_contrast(
        theme_name,
        "toggle_checked",
        toggle_thumb_color(&bridge, true),
        toggle_track_color(&bridge, true),
    );
    assert_contrast(
        theme_name,
        "toggle_unchecked",
        toggle_thumb_color(&bridge, false),
        toggle_track_color(&bridge, false),
    );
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
    for removed in [
        "nav.dashboard",
        "nav.fans",
        "nav.settings",
        "dashboard.title",
        "dashboard.temp_chart",
        "dashboard.util_chart",
        "thermal.fan_apply",
        "settings.save",
        "settings.shortcuts_hint",
        "a11y.win_minimize",
        "a11y.win_maximize",
        "a11y.win_restore",
        "a11y.win_close",
    ] {
        assert!(!tr.contains_key(removed), "dead TR key still present: {removed}");
        assert!(!en.contains_key(removed), "dead EN key still present: {removed}");
    }
    assert!(tr["settings.autostart_failed"].contains("Görev Zamanlayıcı"));
    assert!(en["settings.autostart_failed"].contains("Task Scheduler"));
}

#[test]
fn theme_layout_validation_rejects_invalid_flyout_tokens() {
    let mut bundle = load_bundle();
    bundle.theme.layout.flyout_header_height = 0.0;
    assert!(bundle.theme.validate().is_err());

    let mut bundle = load_bundle();
    bundle.theme.layout.flyout_banner_extra_px = 0.0;
    assert!(bundle.theme.validate().is_err());

    let mut bundle = load_bundle();
    bundle.theme.layout.flyout_height_curve_collapsed = 0.0;
    assert!(bundle.theme.validate().is_err());

    let mut bundle = load_bundle();
    bundle.theme.layout.curve_canvas_height = 0.0;
    assert!(bundle.theme.validate().is_err());
}

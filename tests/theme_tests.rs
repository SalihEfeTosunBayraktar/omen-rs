use std::collections::BTreeSet;
use std::path::PathBuf;

use omen_rs::config::{ConfigBundle, ConfigLoader, ThemeConfig};
use omen_rs::ui::color::{Palette, Rgba};

const MIN_TEXT_CONTRAST: f32 = 4.5;
const MIN_GRAPHIC_CONTRAST: f32 = 3.0;

fn load_bundle() -> ConfigBundle {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    ConfigLoader::load_from_dir(&dir).expect("config loads")
}

fn luminance(c: Rgba) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn blend(fg: Rgba, alpha: f32, bg: Rgba) -> Rgba {
    let mix = |f: f32, b: f32| f * alpha + b * (1.0 - alpha);
    Rgba { r: mix(fg.r, bg.r), g: mix(fg.g, bg.g), b: mix(fg.b, bg.b), a: 1.0 }
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn assert_contrast(theme: &str, label: &str, fg: Rgba, bg: Rgba, min: f32) {
    let ratio = contrast(fg, bg);
    assert!(ratio >= min, "{theme} {label}: contrast {ratio:.2} < {min}");
}

fn assert_theme(theme: &ThemeConfig, name: &str) {
    let p = Palette::from_theme(theme.palette_for(name));
    let tint = theme.layout.accent_tint_alpha;
    for (label, bg) in [("background", p.background), ("surface", p.surface), ("card", p.card)] {
        assert_contrast(name, &format!("text/{label}"), p.text, bg, MIN_TEXT_CONTRAST);
        assert_contrast(name, &format!("muted/{label}"), p.muted, bg, MIN_TEXT_CONTRAST);
        assert_contrast(name, &format!("warning/{label}"), p.warning, bg, MIN_GRAPHIC_CONTRAST);
        assert_contrast(name, &format!("danger/{label}"), p.danger, bg, MIN_GRAPHIC_CONTRAST);
    }
    assert_contrast(name, "selected segment", p.accent, p.surface, MIN_TEXT_CONTRAST);
    assert_contrast(name, "selected chip", p.accent, blend(p.accent, tint, p.card), MIN_TEXT_CONTRAST);
    assert_contrast(name, "toggle knob", p.surface, p.accent, MIN_GRAPHIC_CONTRAST);
}

#[test]
fn every_theme_and_alias_meets_wcag_contrast_for_text_and_controls() {
    let bundle = load_bundle();
    assert_eq!(bundle.theme.theme_order.len(), 5);
    for name in bundle.theme.theme_order.iter().map(String::as_str).chain(["dark", "light"]) {
        assert_theme(&bundle.theme, name);
    }
}

#[test]
fn i18n_catalog_has_tr_en_parity_and_no_emojis() {
    let bundle = load_bundle();
    let tr = bundle.i18n.languages.get("tr").expect("tr");
    let en = bundle.i18n.languages.get("en").expect("en");
    assert_eq!(tr.keys().collect::<BTreeSet<_>>(), en.keys().collect::<BTreeSet<_>>());
    let emoji = |c: char| matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF | 0xFE0E..=0xFE0F | 0x200D);
    for (key, value) in tr.iter().chain(en.iter()) {
        assert!(!value.trim().is_empty(), "empty value for {key}");
        assert!(!value.chars().any(emoji), "emoji in {key}");
    }
    for id in &bundle.theme.theme_order {
        let key = ThemeConfig::theme_i18n_key(id);
        assert_ne!(bundle.i18n.text("en", &key), key, "missing theme label {key}");
    }
}

#[test]
fn theme_validation_rejects_non_positive_tokens() {
    let mut bundle = load_bundle();
    bundle.theme.layout.row_height = 0.0;
    assert!(bundle.theme.validate().is_err());
    let mut bundle = load_bundle();
    bundle.theme.fonts.body = 0.0;
    assert!(bundle.theme.validate().is_err());
    assert!(load_bundle().theme.validate().is_ok());
}

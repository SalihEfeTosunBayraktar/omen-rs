use crate::config::ThemeConfig;
use crate::ui::geometry::RectF;
use crate::ui::items::{Align, HitTarget, Kind, SettingToggle, TextStyle, Tone};
use crate::ui::layout::{build_header, Builder};
use crate::ui::state::UiState;

pub const LANGUAGES: [&str; 2] = ["tr", "en"];
const CHIP_GAP: f32 = 6.0;
const END_BUTTON_W: f32 = 64.0;
const MAX_OGH_ROWS: usize = 6;

pub fn build(b: &mut Builder<'_>, state: &UiState) {
    build_header(b, state);
    b.gap();
    b.caption(state.text("settings.theme"));
    build_theme_chips(b, state);
    b.gap();
    b.caption(state.text("settings.language"));
    let labels = ["settings.lang_tr", "settings.lang_en"].map(|k| state.text(k));
    let lang = LANGUAGES.iter().position(|l| *l == state.language()).unwrap_or(0);
    b.segmented(&labels, lang, HitTarget::Language, true);
    b.gap();
    b.caption(state.text("settings.startup_safety_card"));
    let s = &state.bundle.user_settings;
    let rows = [
        ("settings.autostart_enabled", s.autostart_enabled, SettingToggle::Autostart),
        ("settings.start_minimized", s.start_minimized, SettingToggle::StartMinimized),
        ("settings.auto_apply_on_startup", s.auto_apply_on_startup, SettingToggle::AutoApply),
        ("settings.safe_mode", s.safe_mode, SettingToggle::SafeMode),
        ("settings.confirm_ogh", s.confirm_ogh_override, SettingToggle::ConfirmOgh),
    ];
    for (key, on, toggle) in rows {
        b.toggle_row(state.text(key), on, HitTarget::Setting(toggle), true);
    }
    b.gap();
    build_ogh(b, state);
    build_footer(b, state);
}

// Theme chips flow left to right and wrap; each carries its accent color as a small swatch
fn build_theme_chips(b: &mut Builder<'_>, state: &UiState) {
    let theme: &ThemeConfig = &state.bundle.theme;
    let active = state.active_theme_id().to_string();
    let swatch_w = b.t.chip_height;
    let mut row = b.take(b.t.chip_height);
    let mut x = row.left;
    for (idx, id) in theme.theme_order.iter().enumerate() {
        let text = state.text(&ThemeConfig::theme_i18n_key(id)).to_string();
        let w = (b.measure)(&text, TextStyle::Caption) + b.t.chip_pad * 2.0 + swatch_w * 0.5;
        if x + w > row.right {
            b.y += CHIP_GAP;
            row = b.take(b.t.chip_height);
            x = row.left;
        }
        let swatch = Some(theme.palette_for(id).primary.clone());
        let kind = Kind::Chip { text, selected: *id == active, swatch };
        b.push_hit(RectF::from_xywh(x, row.top, w, row.height()), kind, HitTarget::ThemeChip(idx as u8), true);
        x += w + CHIP_GAP;
    }
}

fn build_ogh(b: &mut Builder<'_>, state: &UiState) {
    let header = b.caption(state.text("coexistence.section_title"));
    let Some(snap) = state.snapshot.as_ref() else { return };
    let stats = &snap.coexistence;
    if stats.processes.is_empty() {
        b.text(header, state.text("coexistence.status_clean"), TextStyle::Caption, Tone::Muted, Align::Right);
        return;
    }
    if stats.conflict_detected {
        let w = (b.measure)(state.text("coexistence.terminate_conflicting"), TextStyle::Caption) + 16.0;
        let rect = RectF::from_xywh(header.right - w, header.top, w, header.height());
        let kind = Kind::TextButton { text: state.text("coexistence.terminate_conflicting").to_string(), tone: Tone::Accent };
        b.push_hit(rect, kind, HitTarget::OghEndConflicting, true);
    }
    for (idx, proc_) in stats.processes.iter().take(MAX_OGH_ROWS).enumerate() {
        let row = b.take(b.t.row_height);
        let end = RectF::from_xywh(row.right - END_BUTTON_W, row.top + 4.0, END_BUTTON_W, row.height() - 8.0);
        let kind = Kind::TextButton { text: state.text("coexistence.terminate_row").to_string(), tone: Tone::Primary };
        b.push_hit(end, kind, HitTarget::OghEnd(idx as u8), true);
        let tone = if proc_.is_conflict { Tone::Warning } else { Tone::Primary };
        let name = RectF { right: end.left - 60.0, ..row };
        b.text(name, &proc_.name, TextStyle::Body, tone, Align::Left);
        let ram = RectF { left: name.right, right: end.left - 8.0, ..row };
        b.text(ram, &format!("{:.0} MB", proc_.working_set_mb), TextStyle::Caption, Tone::Muted, Align::Right);
    }
}

fn build_footer(b: &mut Builder<'_>, state: &UiState) {
    b.gap();
    let line = b.take(1.0);
    b.push(line, Kind::Hairline);
    b.y += 4.0;
    let row = b.take(b.t.row_height);
    let meta = &state.bundle.app.app;
    let version = format!("{} {}", state.text("settings.version"), meta.version);
    b.text(row, &version, TextStyle::Caption, Tone::Muted, Align::Left);
    let text = state.text("settings.reset").to_string();
    let w = (b.measure)(&text, TextStyle::Caption) + 20.0;
    let rect = RectF::from_xywh(row.right - w, row.top + 4.0, w, row.height() - 8.0);
    b.push_hit(rect, Kind::TextButton { text, tone: Tone::Primary }, HitTarget::ResetDefaults, true);
}

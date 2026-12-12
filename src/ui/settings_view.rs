use egui::{RichText, Slider, Ui};

use crate::ui::coexistence_view::render_coexistence_section;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::theme_picker::render_theme_picker;
use crate::ui::widgets::page_heading;

const LANG_TR: &str = "tr";
const LANG_EN: &str = "en";

// Kalıcı kullanıcı ayarları görünümü / Persistent user settings view
pub fn render_settings(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    page_heading(ui, theme, state.text("settings.title"));
    render_feedback(ui, state, theme);
    render_appearance_card(ui, state, theme, actions);
    ui.add_space(theme.config.spacing.md);
    render_polling_card(ui, state, theme, actions);
    ui.add_space(theme.config.spacing.md);
    render_coexistence_section(ui, state, theme, actions);
    ui.add_space(theme.config.spacing.md);
    render_watchdog_info_card(ui, state, theme);
    ui.add_space(theme.config.spacing.md);
    render_action_bar(ui, state, theme, actions);
}

fn render_feedback(ui: &mut Ui, state: &mut UiState, theme: &ThemeBridge) {
    let Some(fb) = state.settings_feedback.clone() else {
        return;
    };
    let accent = if fb.is_error {
        theme.palette.danger
    } else {
        theme.palette.success
    };
    let base = state.text(&fb.message_key);
    let msg = match fb.detail.as_ref() {
        Some(detail) => format!("{base}: {detail}"),
        None => base.to_string(),
    };
    let mut dismiss = false;
    theme.banner_frame(accent).show(ui, |ui| {
        ui.horizontal(|ui| {
            let icon = if fb.is_error { IconId::Alert } else { IconId::Shield };
            ui.add(tinted_icon(icon, theme.config.layout.icon_sm, accent));
            ui.label(RichText::new(msg).color(theme.palette.text_primary));
            if ui.button(state.text("thermal.dismiss")).clicked() {
                dismiss = true;
            }
        });
    });
    if dismiss {
        state.settings_feedback = None;
    }
    ui.add_space(theme.config.spacing.sm);
}

fn render_appearance_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Sun, theme.config.layout.icon_md, theme.palette.primary));
            ui.label(
                RichText::new(state.text("settings.appearance_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.sm);
        render_theme_picker(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.sm);
        render_language_selector(ui, state, actions);
    });
}

fn render_language_selector(ui: &mut Ui, state: &UiState, actions: &mut Vec<UiAction>) {
    ui.horizontal(|ui| {
        ui.label(format!("{}:", state.text("settings.language")));
        let is_tr = state.draft_settings.language.eq_ignore_ascii_case(LANG_TR);
        if ui.selectable_label(is_tr, state.text("settings.lang_tr")).clicked() {
            actions.push(UiAction::SetLanguage(LANG_TR.to_string()));
        }
        if ui.selectable_label(!is_tr, state.text("settings.lang_en")).clicked() {
            actions.push(UiAction::SetLanguage(LANG_EN.to_string()));
        }
    });
}

fn render_polling_card(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let polling = state.bundle.app.polling.clone();
    let title = state.text("settings.polling_card").to_string();
    let refresh_lbl = state.text("settings.refresh_ms").to_string();
    let safe_lbl = state.text("settings.safe_mode").to_string();
    let confirm_lbl = state.text("settings.confirm_ogh").to_string();
    let tray_lbl = state.text("settings.close_to_tray").to_string();

    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Settings, theme.config.layout.icon_md, theme.palette.primary));
            ui.label(RichText::new(title).size(theme.config.typography.heading_md).strong());
        });
        ui.add_space(theme.config.spacing.sm);
        ui.horizontal(|ui| {
            ui.label(format!("{refresh_lbl}:"));
            ui.add(
                Slider::new(
                    &mut state.draft_settings.refresh_ms,
                    polling.ui_min_refresh_ms..=polling.ui_max_refresh_ms,
                )
                .step_by(polling.ui_refresh_step_ms as f64),
            );
        });
        ui.checkbox(&mut state.draft_settings.safe_mode, safe_lbl);
        ui.checkbox(&mut state.draft_settings.confirm_ogh_override, confirm_lbl);
        ui.checkbox(&mut state.draft_settings.close_to_tray, tray_lbl);
        ui.separator();
        render_autostart_toggles(ui, state, actions);
    });
}

fn render_autostart_toggles(ui: &mut Ui, state: &UiState, actions: &mut Vec<UiAction>) {
    let mut autostart = state.bundle.user_settings.autostart_enabled;
    let auto_resp = ui
        .checkbox(&mut autostart, state.text("settings.autostart_enabled"))
        .on_hover_text(state.text("settings.autostart_enabled_tooltip"));
    if auto_resp.changed() {
        actions.push(UiAction::SetAutostartEnabled(autostart));
    }
    let mut minimized = state.bundle.user_settings.start_minimized;
    let min_resp = ui
        .checkbox(&mut minimized, state.text("settings.start_minimized"))
        .on_hover_text(state.text("settings.start_minimized_tooltip"));
    if min_resp.changed() {
        actions.push(UiAction::SetStartMinimized(minimized));
    }
    let mut auto_apply = state.bundle.user_settings.auto_apply_on_startup;
    let apply_resp = ui
        .checkbox(&mut auto_apply, state.text("settings.auto_apply_on_startup"))
        .on_hover_text(state.text("settings.auto_apply_on_startup_tooltip"));
    if apply_resp.changed() {
        actions.push(UiAction::SetAutoApplyOnStartup(auto_apply));
    }
}

fn render_watchdog_info_card(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    let app = &state.bundle.app;
    let p = &theme.palette;
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Activity, theme.config.layout.icon_md, p.secondary));
            ui.label(
                RichText::new(state.text("settings.watchdog_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.xs);
        ui.label(format!("{}: {}", state.text("settings.target_board"), app.app.target_board));
        ui.label(format!("{}: {}", state.text("settings.target_model"), app.app.target_model));
        ui.label(format!(
            "{}: {}s · {}: {}s",
            state.text("settings.keepalive_secs"),
            app.watchdog.keepalive_interval_secs,
            state.text("settings.ec_timeout_secs"),
            app.watchdog.ec_timeout_secs
        ));
        ui.add_space(theme.config.spacing.xs);
        ui.label(
            RichText::new(state.text("settings.shortcuts_hint"))
                .size(theme.config.typography.caption)
                .color(p.text_muted),
        );
    });
}

fn render_action_bar(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal(|ui| {
        if ui.button(state.text("settings.save")).clicked() {
            actions.push(UiAction::SaveSettings);
        }
        ui.add_space(theme.config.spacing.sm);
        if ui.button(state.text("settings.reset")).clicked() {
            actions.push(UiAction::ResetSettings);
        }
    });
}

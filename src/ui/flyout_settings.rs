use egui::{Align, Layout, RichText, Slider, Ui};

use crate::ui::flyout_ogh::render_compact_ogh_card;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::theme_picker::render_theme_picker;
use crate::ui::widgets::segmented_bar;

const LANG_TR: &str = "tr";
const LANG_EN: &str = "en";

// 404px açılır pencere içi kompakt ayarlar görünümü / Compact 404px in-flyout settings view
pub fn render_flyout_settings(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    render_settings_feedback(ui, state, theme);
    render_appearance_card(ui, state, theme, actions);
    ui.add_space(theme.config.spacing.sm);
    render_startup_safety_card(ui, state, theme, actions);
    ui.add_space(theme.config.spacing.sm);
    render_compact_ogh_card(ui, state, theme, actions);
}

fn render_settings_feedback(ui: &mut Ui, state: &mut UiState, theme: &ThemeBridge) {
    let Some(fb) = state.settings_feedback.clone().filter(|f| f.is_error) else {
        return;
    };
    let accent = theme.palette.danger;
    let base = state.text(&fb.message_key);
    let msg = fb.detail.as_ref().map_or_else(|| base.to_string(), |d| format!("{base}: {d}"));
    let cap = theme.config.typography.caption;
    let mut dismiss = false;
    theme.banner_frame(accent).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let row_size = egui::vec2(ui.available_width(), 0.0);
        ui.allocate_ui_with_layout(row_size, Layout::right_to_left(Align::Center), |ui| {
            if ui.button(RichText::new(state.text("thermal.dismiss")).size(cap)).clicked() {
                dismiss = true;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(tinted_icon(IconId::Alert, theme.config.layout.icon_sm, accent));
                let rt = RichText::new(&msg).size(cap).color(theme.palette.text_primary);
                ui.add(egui::Label::new(rt).wrap());
            });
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
        ui.label(
            RichText::new(state.text("settings.appearance_card"))
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted)
                .strong(),
        );
        ui.add_space(theme.config.spacing.xs);
        render_theme_picker(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.sm);
        let labels = [state.text("settings.lang_tr"), state.text("settings.lang_en")];
        let active_idx = usize::from(!state.language().eq_ignore_ascii_case(LANG_TR));
        if let Some(idx) = segmented_bar(ui, theme, &labels, active_idx) {
            let next_lang = if idx == 0 { LANG_TR } else { LANG_EN };
            if !state.language().eq_ignore_ascii_case(next_lang) {
                actions.push(UiAction::SetLanguage(next_lang.to_string()));
            }
        }
    });
}

fn render_startup_safety_card(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let title = state.text("settings.startup_safety_card").to_string();
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(title)
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted)
                .strong(),
        );
        ui.add_space(theme.config.spacing.xs);
        render_auto_saving_toggles(ui, state, actions);
        ui.add_space(theme.config.spacing.xs);
        render_refresh_slider(ui, state, theme, actions);
    });
}

fn render_auto_saving_toggles(ui: &mut Ui, state: &UiState, actions: &mut Vec<UiAction>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let prefs = &state.bundle.user_settings;
    let mut autostart = prefs.autostart_enabled;
    if ui
        .checkbox(&mut autostart, state.text("settings.autostart_enabled"))
        .on_hover_text(state.text("settings.autostart_enabled_tooltip"))
        .changed()
    {
        actions.push(UiAction::SetAutostartEnabled(autostart));
    }
    let mut minimized = prefs.start_minimized;
    if ui
        .checkbox(&mut minimized, state.text("settings.start_minimized"))
        .on_hover_text(state.text("settings.start_minimized_tooltip"))
        .changed()
    {
        actions.push(UiAction::SetStartMinimized(minimized));
    }
    let mut auto_apply = prefs.auto_apply_on_startup;
    if ui
        .checkbox(&mut auto_apply, state.text("settings.auto_apply_on_startup"))
        .on_hover_text(state.text("settings.auto_apply_on_startup_tooltip"))
        .changed()
    {
        actions.push(UiAction::SetAutoApplyOnStartup(auto_apply));
    }
    let mut safe_mode = prefs.safe_mode;
    if ui
        .checkbox(&mut safe_mode, state.text("settings.safe_mode"))
        .on_hover_text(state.text("a11y.safe_mode_toggle"))
        .changed()
    {
        actions.push(UiAction::SetSafeMode(safe_mode));
    }
    let mut confirm_ogh = prefs.confirm_ogh_override;
    if ui.checkbox(&mut confirm_ogh, state.text("settings.confirm_ogh")).changed() {
        actions.push(UiAction::SetConfirmOghOverride(confirm_ogh));
    }
}

fn render_refresh_slider(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let polling = state.bundle.app.polling.clone();
    let cap = theme.config.typography.caption;
    let label = state.text("settings.refresh_ms").to_string();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&label).size(cap).color(theme.palette.text_muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{} ms", state.draft_settings.refresh_ms))
                    .size(cap)
                    .monospace()
                    .color(theme.palette.text_primary)
                    .strong(),
            );
        });
    });
    let avail_w = ui.available_width();
    let range = polling.ui_min_refresh_ms..=polling.ui_max_refresh_ms;
    let resp = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = avail_w;
            ui.add(
                Slider::new(&mut state.draft_settings.refresh_ms, range)
                    .step_by(polling.ui_refresh_step_ms as f64)
                    .show_value(false),
            )
        })
        .inner;
    if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
        actions.push(UiAction::SetRefreshInterval(state.draft_settings.refresh_ms));
    }
}

use egui::{Label, RichText, Ui};

use crate::ui::guard_banner::render_thermal_guard_banner;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;

// Termal sekmesindeki uyarı, OGH onay ve geri bildirim şeritleri / Thermal alert & feedback banners
pub fn render_thermal_banners(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    if let Some(snap) = state.snapshot.as_ref() {
        render_thermal_guard_banner(ui, state, theme, &snap.thermal_guard_status);
    }
    let mut warnings = Vec::new();
    if !state.elevated {
        warnings.push(state.text("thermal.elevation_banner"));
    }
    if state.has_ogh_conflict() {
        warnings.push(state.text("probe.ogh_warning"));
    }
    if !warnings.is_empty() {
        render_combined_warnings(ui, theme, &warnings);
    }
    render_ogh_confirmation_banner(ui, state, theme, actions);
    render_feedback_banner(ui, state, theme);
}

fn render_combined_warnings(ui: &mut Ui, theme: &ThemeBridge, messages: &[&str]) {
    theme.banner_frame(theme.palette.warning).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for message in messages {
            ui.horizontal(|ui| {
                ui.add(tinted_icon(IconId::Alert, theme.config.layout.icon_sm, theme.palette.warning));
                ui.add(
                    Label::new(
                        RichText::new(*message)
                            .size(theme.config.typography.caption)
                            .color(theme.palette.text_primary),
                    )
                    .wrap(),
                );
            });
        }
    });
    ui.add_space(theme.config.spacing.sm);
}

// OGH çakışması etkinken yazma öncesi onay şeridi / Inline OGH conflict write confirmation banner
fn render_ogh_confirmation_banner(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    if state.pending_ogh_action.is_none() {
        return;
    }
    let p = &theme.palette;
    theme.banner_frame(p.warning).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Alert, theme.config.layout.icon_md, p.warning));
            ui.vertical(|ui| {
                ui.label(RichText::new(state.text("thermal.ogh_confirm_title")).color(p.text_primary).strong());
                ui.label(
                    RichText::new(state.text("thermal.ogh_confirm_desc"))
                        .size(theme.config.typography.caption)
                        .color(p.text_muted),
                );
                ui.add_space(theme.config.spacing.xs);
                ui.horizontal(|ui| {
                    if ui.button(state.text("thermal.ogh_confirm_apply")).clicked() {
                        actions.push(UiAction::ConfirmPendingOghAction);
                    }
                    if ui.button(state.text("thermal.ogh_confirm_cancel")).clicked() {
                        actions.push(UiAction::CancelPendingOghAction);
                    }
                });
            });
        });
    });
    ui.add_space(theme.config.spacing.sm);
}

// Kapatılabilir komut geri bildirim şeridi (Termal ve OGH sekmelerinde paylaşılır) / Shared dismissible banner
pub fn render_feedback_banner(ui: &mut Ui, state: &mut UiState, theme: &ThemeBridge) {
    let Some(fb) = state.feedback.clone() else {
        return;
    };
    let (icon, accent) = if fb.is_error {
        (IconId::Alert, theme.palette.danger)
    } else {
        (IconId::Shield, theme.palette.success)
    };
    let base = state.text(&fb.message_key);
    let msg = match fb.detail {
        Some(ref d) => format!("{base} ({d})"),
        None => base.to_string(),
    };
    let mut dismiss = false;
    theme.banner_frame(accent).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 0.0),
            egui::Layout::right_to_left(egui::Align::Min),
            |ui| {
                if ui.button(state.text("thermal.dismiss")).clicked() {
                    dismiss = true;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.add(tinted_icon(icon, theme.config.layout.icon_md, accent));
                    ui.add(
                        Label::new(RichText::new(msg).color(theme.palette.text_primary)).wrap(),
                    );
                });
            },
        );
    });
    if dismiss {
        state.feedback = None;
    }
    ui.add_space(theme.config.spacing.sm);
}

use egui::{Align, CornerRadius, Frame, Label, Layout, Margin, RichText, Stroke, Ui};

use crate::ui::guard_banner::render_thermal_guard_banner;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{with_alpha, ThemeBridge, ALPHA_BANNER_BG};

const COMPACT_BANNER_PAD_X: i8 = 8;
const COMPACT_BANNER_PAD_Y: i8 = 6;
const BANNER_BORDER_ALPHA: u8 = 110;

// Ana açılır görünümdeki koşullu uyarı, OGH onay ve geri bildirim şeritleri / Conditional flyout alerts
pub fn render_thermal_banners(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    if let Some(snap) = state.snapshot.as_ref() {
        render_thermal_guard_banner(ui, state, theme, &snap.thermal_guard_status);
    }
    if state.snapshot.is_some() && !state.elevated {
        render_single_line_warning(ui, theme, state.text("flyout.non_admin_notice"));
    }
    render_ogh_confirmation_banner(ui, state, theme, actions);
    render_feedback_banner(ui, state, theme);
}

fn render_single_line_warning(ui: &mut Ui, theme: &ThemeBridge, message: &str) {
    compact_banner_frame(theme, theme.palette.warning).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
            ui.add(tinted_icon(IconId::Alert, theme.config.layout.icon_sm, theme.palette.warning));
            ui.add(
                Label::new(
                    RichText::new(message)
                        .size(theme.config.typography.caption)
                        .color(theme.palette.text_primary),
                )
                .truncate(),
            )
            .on_hover_text(message);
        });
    });
    ui.add_space(theme.config.spacing.sm);
}

// OGH çakışması etkinken yazma öncesi kompakt satır içi onay şeridi / Inline OGH conflict confirm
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
    let cap = theme.config.typography.caption;
    compact_banner_frame(theme, p.warning).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Alert, theme.config.layout.icon_sm, p.warning));
            ui.add(
                Label::new(
                    RichText::new(state.text("thermal.ogh_confirm_title"))
                        .size(cap)
                        .color(p.text_primary)
                        .strong(),
                )
                .truncate(),
            );
        });
        ui.add_space(theme.config.spacing.xs);
        ui.horizontal(|ui| {
            if ui.button(RichText::new(state.text("thermal.ogh_confirm_apply")).size(cap)).clicked()
            {
                actions.push(UiAction::ConfirmPendingOghAction);
            }
            if ui.button(RichText::new(state.text("thermal.ogh_confirm_cancel")).size(cap)).clicked()
            {
                actions.push(UiAction::CancelPendingOghAction);
            }
        });
    });
    ui.add_space(theme.config.spacing.sm);
}

// Kapatılabilir komut geri bildirim şeridi / Compact dismissible command feedback banner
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
    let cap = theme.config.typography.caption;
    let mut dismiss = false;
    compact_banner_frame(theme, accent).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 0.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                if ui.button(RichText::new(state.text("thermal.dismiss")).size(cap)).clicked() {
                    dismiss = true;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(tinted_icon(icon, theme.config.layout.icon_sm, accent));
                    ui.add(
                        Label::new(RichText::new(&msg).size(cap).color(theme.palette.text_primary))
                            .wrap(),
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

fn compact_banner_frame(theme: &ThemeBridge, accent: egui::Color32) -> Frame {
    Frame::new()
        .fill(with_alpha(accent, ALPHA_BANNER_BG))
        .stroke(Stroke::new(
            theme.config.layout.stroke_width,
            with_alpha(accent, BANNER_BORDER_ALPHA),
        ))
        .corner_radius(CornerRadius::same(theme.config.radii.md as u8))
        .inner_margin(Margin::symmetric(COMPACT_BANNER_PAD_X, COMPACT_BANNER_PAD_Y))
}

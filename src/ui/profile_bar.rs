use egui::{Align, Button, CornerRadius, Frame, Key, Layout, Margin, RichText, Stroke, TextEdit, Ui};

use crate::model::fan_curve::SavedFanProfile;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{blend_over, with_alpha, ThemeBridge, SELECTED_BG_ALPHA};

const PROFILE_INPUT_WIDTH: f32 = 160.0;
const CHIP_PAD_X: f32 = 8.0;
const CHIP_PAD_Y: f32 = 2.0;

// 404px eğri paneli için kompakt kayıtlı profil şeridi / Compact saved fan profiles strip
pub fn render_profile_bar(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    profile_bar_frame(theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if state.profile_ui.creating {
            render_create_inline(ui, state, theme, actions);
            return;
        }
        render_chips_and_add(ui, state, theme, actions);
        render_active_profile_actions(ui, state, theme, actions);
    });
}

fn render_chips_and_add(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let profiles: Vec<SavedFanProfile> = state.saved_fan_profiles().to_vec();
    let active_id = state.bundle.user_settings.active_fan_profile_id.clone();
    let can_add = profiles.len() < state.bundle.app.fan_curve.max_saved_profiles;
    let create_tip = state.text("a11y.profile_create").to_string();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
        if profiles.is_empty() {
            ui.label(
                RichText::new(state.text("profile.bar_title"))
                    .size(theme.config.typography.caption)
                    .color(theme.palette.text_muted),
            );
        } else {
            for profile in &profiles {
                let selected = active_id.as_deref() == Some(profile.id.as_str());
                if render_profile_chip(ui, theme, &profile.name, selected).clicked() {
                    actions.push(UiAction::SelectFanProfile(profile.id.clone()));
                }
            }
        }
        if can_add
            && ui
                .add(Button::new(RichText::new("+").size(theme.config.typography.caption).strong()))
                .on_hover_text(create_tip)
                .clicked()
        {
            state.profile_ui.creating = true;
            state.profile_ui.cancel_rename();
        }
    });
}

fn render_create_inline(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let placeholder = state.text("profile.new_placeholder").to_string();
    let confirm_text = state.text("profile.rename_confirm").to_string();
    let cancel_text = state.text("profile.rename_cancel").to_string();
    let max_len = state.bundle.app.fan_curve.max_profile_name_len;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
        let resp = ui.add(
            TextEdit::singleline(&mut state.profile_ui.new_name)
                .hint_text(placeholder)
                .char_limit(max_len)
                .desired_width(PROFILE_INPUT_WIDTH),
        );
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if enter || ui.button(confirm_text).clicked() {
            actions.push(UiAction::CreateFanProfile(state.profile_ui.new_name.clone()));
        }
        if escape || ui.button(cancel_text).clicked() {
            state.profile_ui.creating = false;
            state.profile_ui.new_name.clear();
        }
    });
}

fn render_profile_chip(
    ui: &mut Ui,
    theme: &ThemeBridge,
    name: &str,
    selected: bool,
) -> egui::Response {
    let p = &theme.palette;
    let cap = theme.config.typography.caption;
    let (fill, stroke, text) = if selected {
        let bg = blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface);
        (bg, Stroke::new(theme.config.layout.stroke_width, p.primary), RichText::new(name).size(cap).color(p.primary).strong())
    } else {
        (p.card, Stroke::new(theme.config.layout.stroke_width, p.border), RichText::new(name).size(cap).color(p.text_primary))
    };
    let button = Button::new(text)
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(CHIP_PAD_X, CHIP_PAD_Y);
        ui.add(button)
    })
    .inner
}

fn render_active_profile_actions(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let Some(active) = state.active_fan_profile().cloned() else {
        return;
    };
    ui.add_space(theme.config.spacing.xs);
    if state.profile_ui.renaming_id.as_deref() == Some(active.id.as_str()) {
        render_inline_rename(ui, state, theme, &active.id, actions);
    } else {
        render_active_buttons(ui, state, theme, &active, actions);
    }
}

fn render_active_buttons(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    active: &SavedFanProfile,
    actions: &mut Vec<UiAction>,
) {
    let cap = theme.config.typography.caption;
    let rename_text = state.text("profile.rename_button").to_string();
    let rename_tip = state.text("a11y.profile_rename").to_string();
    let delete_text = state.text("profile.delete_button").to_string();
    let delete_tip = state.text("a11y.profile_delete").to_string();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
        ui.label(RichText::new(&active.name).size(cap).color(theme.palette.text_muted).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
            let del_btn = Button::new(RichText::new(delete_text).size(cap).color(theme.palette.danger));
            if ui.add(del_btn).on_hover_text(delete_tip).clicked() {
                actions.push(UiAction::DeleteFanProfile(active.id.clone()));
            }
            if ui.button(RichText::new(rename_text).size(cap)).on_hover_text(rename_tip).clicked() {
                state.profile_ui.start_rename(&active.id, &active.name);
            }
        });
    });
}

fn render_inline_rename(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    active_id: &str,
    actions: &mut Vec<UiAction>,
) {
    let confirm_text = state.text("profile.rename_confirm").to_string();
    let cancel_text = state.text("profile.rename_cancel").to_string();
    let max_len = state.bundle.app.fan_curve.max_profile_name_len;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
        let resp = ui.add(
            TextEdit::singleline(&mut state.profile_ui.rename_input)
                .char_limit(max_len)
                .desired_width(PROFILE_INPUT_WIDTH),
        );
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if enter || ui.button(confirm_text).clicked() {
            actions.push(UiAction::RenameFanProfile {
                id: active_id.to_string(),
                new_name: state.profile_ui.rename_input.clone(),
            });
        }
        if escape || ui.button(cancel_text).clicked() {
            state.profile_ui.cancel_rename();
        }
    });
}

fn profile_bar_frame(theme: &ThemeBridge) -> Frame {
    let pad_x = theme.config.spacing.sm as i8;
    let pad_y = theme.config.spacing.xs as i8;
    Frame::new()
        .fill(theme.palette.surface)
        .stroke(Stroke::new(theme.config.layout.stroke_width, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8))
        .inner_margin(Margin::symmetric(pad_x, pad_y))
}

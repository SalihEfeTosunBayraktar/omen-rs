use egui::{Align, Button, Color32, CornerRadius, Key, Layout, RichText, Stroke, TextEdit, Ui};

use crate::model::fan_curve::SavedFanProfile;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{
    blend_over, with_alpha, ThemeBridge, SELECTED_BG_ALPHA, SELECTED_BORDER_ALPHA,
};
use crate::ui::widgets::apply_danger_hover_visuals;

const PROFILE_INPUT_WIDTH: f32 = 160.0;
const CHIP_PAD_X: f32 = 7.0;
const CHIP_PAD_Y: f32 = 2.0;

// Eğri kartı içinde düz ve çerçevesiz kayıtlı profil şeridi / Flat borderless saved profile strip
pub fn render_profile_bar(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    if state.profile_ui.creating {
        render_create_inline(ui, state, theme, actions);
        return;
    }
    if let Some(active) = state.active_fan_profile().cloned() {
        if state.profile_ui.renaming_id.as_deref() == Some(active.id.as_str()) {
            render_inline_rename(ui, state, theme, &active.id, actions);
            return;
        }
    }
    render_flat_profile_row(ui, state, theme, actions);
}

fn render_flat_profile_row(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let active = state.active_fan_profile().cloned();
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 0.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = theme.config.spacing.xs;
            if let Some(ref prof) = active {
                render_inline_action_links(ui, state, theme, prof, actions);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                render_chips_and_add(ui, state, theme, actions);
            });
        },
    );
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
        ui.spacing_mut().item_spacing = egui::vec2(theme.config.spacing.xs, theme.config.spacing.xs);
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
        if can_add && render_add_chip(ui, theme, &create_tip).clicked() {
            state.profile_ui.start_create();
        }
    });
}

fn render_add_chip(ui: &mut Ui, theme: &ThemeBridge, tooltip: &str) -> egui::Response {
    let p = &theme.palette;
    let btn = Button::new(
        RichText::new("+")
            .size(theme.config.typography.caption)
            .color(p.text_muted)
            .strong(),
    )
    .fill(Color32::TRANSPARENT)
    .stroke(Stroke::new(theme.config.layout.stroke_width, p.border))
    .corner_radius(CornerRadius::same(theme.config.radii.sm as u8));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(CHIP_PAD_X, CHIP_PAD_Y);
        ui.add(btn).on_hover_text(tooltip)
    })
    .inner
}

fn render_profile_chip(
    ui: &mut Ui,
    theme: &ThemeBridge,
    name: &str,
    selected: bool,
) -> egui::Response {
    let p = &theme.palette;
    let cap = theme.config.typography.caption;
    let stroke_w = theme.config.layout.stroke_width;
    let (fill, stroke, text) = if selected {
        let bg = blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface);
        let border = Stroke::new(stroke_w, with_alpha(p.primary, SELECTED_BORDER_ALPHA));
        (bg, border, RichText::new(name).size(cap).color(p.text_primary).strong())
    } else {
        (Color32::TRANSPARENT, Stroke::new(stroke_w, p.border), RichText::new(name).size(cap).color(p.text_muted))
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

fn render_inline_action_links(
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
    let del_btn = muted_link_button(&delete_text, cap, theme);
    let del_clicked = ui
        .scope(|ui| {
            apply_danger_hover_visuals(ui, theme);
            ui.add(del_btn).on_hover_text(delete_tip).clicked()
        })
        .inner;
    if del_clicked {
        actions.push(UiAction::DeleteFanProfile(active.id.clone()));
    }
    let ren_btn = muted_link_button(&rename_text, cap, theme);
    if ui.add(ren_btn).on_hover_text(rename_tip).clicked() {
        state.profile_ui.start_rename(&active.id, &active.name);
    }
}

fn muted_link_button<'a>(label: &'a str, size: f32, theme: &ThemeBridge) -> Button<'a> {
    Button::new(RichText::new(label).size(size).color(theme.palette.text_muted))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8))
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
        if state.profile_ui.take_focus_request() {
            resp.request_focus();
        }
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if enter || ui.button(confirm_text).clicked() {
            actions.push(UiAction::CreateFanProfile(state.profile_ui.new_name.clone()));
        }
        if escape || ui.button(cancel_text).clicked() {
            state.profile_ui.cancel_create();
        }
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
        if state.profile_ui.take_focus_request() {
            resp.request_focus();
        }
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

use egui::{Button, CornerRadius, Frame, Key, Margin, RichText, Stroke, TextEdit, Ui};

use crate::model::fan_curve::SavedFanProfile;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::sidebar::SELECTED_BG_ALPHA;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{blend_over, with_alpha, ThemeBridge};

const PROFILE_INPUT_WIDTH: f32 = 156.0;
const CHIP_PAD_X: f32 = 10.0;
const CHIP_PAD_Y: f32 = 4.0;

// Özel fan eğrisi kartı içi kayıtlı profil yönetim çubuğu / Saved custom fan profiles bar
pub fn render_profile_bar(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    profile_bar_frame(theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_header_and_create(ui, state, theme, actions);
        ui.add_space(theme.config.spacing.xs);
        render_profile_chips(ui, state, theme, actions);
        render_active_profile_actions(ui, state, theme, actions);
    });
}

fn render_header_and_create(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let title = state.text("profile.bar_title").to_string();
    let count = state.saved_fan_profiles().len();
    let max_count = state.bundle.app.fan_curve.max_saved_profiles;

    ui.horizontal_wrapped(|ui| {
        ui.add(tinted_icon(IconId::Fan, theme.config.layout.icon_sm, theme.palette.primary));
        ui.label(RichText::new(title).size(theme.config.typography.body).strong());
        ui.label(
            RichText::new(format!("({count}/{max_count})"))
                .size(theme.config.typography.caption)
                .monospace()
                .color(theme.palette.text_muted),
        );
        render_create_form(ui, state, actions);
    });
}

fn render_create_form(ui: &mut Ui, state: &mut UiState, actions: &mut Vec<UiAction>) {
    let placeholder = state.text("profile.new_placeholder").to_string();
    let create_label = state.text("profile.create_button").to_string();
    let create_tip = state.text("a11y.profile_create").to_string();
    let max_name_len = state.bundle.app.fan_curve.max_profile_name_len;

    let input_resp = ui.add(
        TextEdit::singleline(&mut state.profile_ui.new_name)
            .hint_text(placeholder)
            .char_limit(max_name_len)
            .desired_width(PROFILE_INPUT_WIDTH),
    );
    let enter_pressed = input_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let create_clicked = ui.button(create_label).on_hover_text(create_tip).clicked();
    if enter_pressed || create_clicked {
        actions.push(UiAction::CreateFanProfile(
            state.profile_ui.new_name.clone(),
        ));
    }
}

fn render_profile_chips(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let profiles = state.saved_fan_profiles();
    if profiles.is_empty() {
        ui.label(
            RichText::new(state.text("profile.empty_hint"))
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted),
        );
        return;
    }
    let active_id = state.bundle.user_settings.active_fan_profile_id.as_deref();
    ui.horizontal_wrapped(|ui| {
        for profile in profiles {
            let selected = active_id == Some(profile.id.as_str());
            if render_profile_chip(ui, theme, &profile.name, selected).clicked() {
                actions.push(UiAction::SelectFanProfile(profile.id.clone()));
            }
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
    let (fill, stroke, text) = if selected {
        let bg = blend_over(with_alpha(p.primary, SELECTED_BG_ALPHA), p.surface);
        (
            bg,
            Stroke::new(theme.config.layout.stroke_width, p.primary),
            RichText::new(name).color(p.primary).strong(),
        )
    } else {
        (
            p.card,
            Stroke::new(theme.config.layout.stroke_width, p.border),
            RichText::new(name).color(p.text_primary),
        )
    };
    let button = Button::new(text)
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8))
        .min_size(egui::vec2(0.0, CHIP_PAD_Y * 2.0 + theme.config.typography.body));
    let mut inner = ui.spacing().button_padding;
    inner.x = CHIP_PAD_X;
    inner.y = CHIP_PAD_Y;
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = inner;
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
        render_inline_rename(ui, state, &active.id, actions);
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
    let active_label = state.text("profile.active_label").to_string();
    let rename_text = state.text("profile.rename_button").to_string();
    let rename_tip = state.text("a11y.profile_rename").to_string();
    let delete_text = state.text("profile.delete_button").to_string();
    let delete_tip = state.text("a11y.profile_delete").to_string();

    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{active_label}: {}", active.name))
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted),
        );
        if ui.button(rename_text).on_hover_text(rename_tip).clicked() {
            state.profile_ui.start_rename(&active.id, &active.name);
        }
        let del_btn = Button::new(RichText::new(delete_text).color(theme.palette.danger));
        if ui.add(del_btn).on_hover_text(delete_tip).clicked() {
            actions.push(UiAction::DeleteFanProfile(active.id.clone()));
        }
    });
}

fn render_inline_rename(
    ui: &mut Ui,
    state: &mut UiState,
    active_id: &str,
    actions: &mut Vec<UiAction>,
) {
    let confirm_text = state.text("profile.rename_confirm").to_string();
    let cancel_text = state.text("profile.rename_cancel").to_string();
    let max_len = state.bundle.app.fan_curve.max_profile_name_len;

    ui.horizontal_wrapped(|ui| {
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
    let pad = theme.config.spacing.sm as i8;
    Frame::new()
        .fill(theme.palette.surface)
        .stroke(Stroke::new(
            theme.config.layout.stroke_width,
            theme.palette.border,
        ))
        .corner_radius(CornerRadius::same(theme.config.radii.md as u8))
        .inner_margin(Margin::same(pad))
}

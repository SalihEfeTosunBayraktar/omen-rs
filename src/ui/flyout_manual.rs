use egui::{Align, Label, Layout, RichText, Slider, Ui};

use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::widgets::header_icon_button;

const ROW_ICON_SIZE: f32 = 14.0;

// Değiştirilen manuel fan sürgüsü ekseni / Identifies which manual fan slider changed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualFanAxis {
    Cpu,
    Gpu,
}

// Bağlı sürgü modu açıksa değişen seviyeyi diğer fana eşitler / Mirrors manual level when linked
pub fn sync_manual_fan_levels(
    cpu_level: &mut u8,
    gpu_level: &mut u8,
    changed: ManualFanAxis,
    linked: bool,
    bounds: (u8, u8),
) {
    *cpu_level = (*cpu_level).clamp(bounds.0, bounds.1);
    *gpu_level = (*gpu_level).clamp(bounds.0, bounds.1);
    if !linked {
        return;
    }
    match changed {
        ManualFanAxis::Cpu => *gpu_level = *cpu_level,
        ManualFanAxis::Gpu => *cpu_level = *gpu_level,
    }
}

// Bağlanabilir CPU+GPU manuel fan hızı sürgü kartı (anında uygular) / Linked manual fan sliders card
pub fn render_manual_panel(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    let bounds = state.fan_bounds();
    let title = state.text("flyout.fan_speed").to_string();
    let link_tip = state.text("a11y.link_fans").to_string();

    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_manual_header(ui, state, theme, &title, &link_tip, bounds, writable, actions);
        ui.add_space(theme.config.spacing.sm);
        ui.add_enabled_ui(writable, |ui| {
            let cpu_commit = render_axis_slider(ui, state, theme, ManualFanAxis::Cpu, bounds);
            ui.add_space(theme.config.spacing.sm);
            let gpu_commit = render_axis_slider(ui, state, theme, ManualFanAxis::Gpu, bounds);
            if cpu_commit || gpu_commit {
                actions.push(UiAction::ApplyFanManual {
                    cpu_level: state.manual_cpu_level,
                    gpu_level: state.manual_gpu_level,
                });
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_manual_header(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    title: &str,
    link_tip: &str,
    bounds: (u8, u8),
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted)
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clicked = header_icon_button(
                ui,
                theme,
                IconId::Link,
                link_tip,
                state.link_manual_fans,
                false,
            )
            .clicked();
            if clicked {
                toggle_fan_link(state, bounds, writable, actions);
            }
        });
    });
}

fn toggle_fan_link(
    state: &mut UiState,
    bounds: (u8, u8),
    writable: bool,
    actions: &mut Vec<UiAction>,
) {
    state.link_manual_fans = !state.link_manual_fans;
    if state.link_manual_fans && state.manual_cpu_level != state.manual_gpu_level {
        sync_manual_fan_levels(
            &mut state.manual_cpu_level,
            &mut state.manual_gpu_level,
            ManualFanAxis::Cpu,
            true,
            bounds,
        );
        if writable {
            actions.push(UiAction::ApplyFanManual {
                cpu_level: state.manual_cpu_level,
                gpu_level: state.manual_gpu_level,
            });
        }
    }
}

fn render_axis_slider(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    axis: ManualFanAxis,
    bounds: (u8, u8),
) -> bool {
    let rpm_mult = state.bundle.app.wmi.rpm_multiplier;
    let (icon, accent, key, level) = match axis {
        ManualFanAxis::Cpu => (IconId::Cpu, theme.palette.chart_cpu, "flyout.cpu_fan", &mut state.manual_cpu_level),
        ManualFanAxis::Gpu => (IconId::Gpu, theme.palette.chart_gpu, "flyout.gpu_fan", &mut state.manual_gpu_level),
    };
    let label = state.bundle.i18n.text(&state.bundle.user_settings.language, key);
    let (changed, commit) = render_fan_slider_row(ui, theme, icon, accent, label, level, bounds, rpm_mult);
    if changed {
        sync_manual_fan_levels(
            &mut state.manual_cpu_level,
            &mut state.manual_gpu_level,
            axis,
            state.link_manual_fans,
            bounds,
        );
    }
    commit
}

// Sürgü satırını çizer; (değişti, donanıma uygula) çiftini döndürür / Renders slider row -> (changed, commit)
#[allow(clippy::too_many_arguments)]
fn render_fan_slider_row(
    ui: &mut Ui,
    theme: &ThemeBridge,
    icon: IconId,
    accent: egui::Color32,
    label: &str,
    level: &mut u8,
    bounds: (u8, u8),
    rpm_mult: u32,
) -> (bool, bool) {
    let rpm = u32::from(*level) * rpm_mult;
    let body = theme.config.typography.body;
    ui.horizontal(|ui| {
        ui.add(tinted_icon(icon, ROW_ICON_SIZE, accent));
        ui.add(Label::new(RichText::new(label).size(body).color(theme.palette.text_primary)).truncate());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(format!("~{rpm} RPM")).size(body).monospace().color(theme.palette.text_primary).strong());
        });
    });
    let avail_w = ui.available_width();
    let resp = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = avail_w;
            ui.add(Slider::new(level, bounds.0..=bounds.1).show_value(false))
        })
        .inner;
    (resp.changed(), resp.drag_stopped() || (resp.changed() && !resp.dragged()))
}

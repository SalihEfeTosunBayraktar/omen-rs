use egui::{Align, Button, CornerRadius, Frame, Label, Layout, Margin, RichText, Stroke, Ui};

use crate::model::telemetry::{CoexistenceProcess, CoexistenceStats};
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{blend_over, with_alpha, ThemeBridge, ALPHA_PILL_BG};
use crate::ui::widgets::{progress_bar, status_pill};

const MIN_SCALE_MB: f64 = 1.0;
const ROW_PAD_X: i8 = 8;
const ROW_PAD_Y: i8 = 5;

// Ayarlar içi 404px kompakt HP OGH uyumluluk ve bellek karşılaştırma kartı / Compact OGH card
pub fn render_compact_ogh_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let Some(coexistence) = state.snapshot.as_ref().map(|s| s.coexistence.clone()) else {
        return;
    };
    theme.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_ogh_header(ui, state, theme, &coexistence, actions);
        ui.add_space(theme.config.spacing.xs);
        render_compact_ram_bars(ui, state, theme, &coexistence);
        ui.add_space(theme.config.spacing.sm);
        render_compact_process_list(ui, state, theme, &coexistence, actions);
    });
}

fn render_ogh_header(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
    actions: &mut Vec<UiAction>,
) {
    let p = &theme.palette;
    ui.horizontal(|ui| {
        ui.add(tinted_icon(IconId::Memory, theme.config.layout.icon_sm, p.text_muted));
        ui.label(
            RichText::new(state.text("coexistence.section_title"))
                .size(theme.config.typography.caption)
                .color(p.text_muted)
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if stats.conflict_detected {
                let label = state.text("coexistence.terminate_conflicting");
                let tip = state.text("coexistence.terminate_conflicting_tip");
                if ui.add(danger_action_button(label, theme)).on_hover_text(tip).clicked() {
                    actions.push(UiAction::TerminateConflictingOgh);
                }
            } else {
                status_pill(ui, theme, IconId::Shield, state.text("coexistence.status_clean"), p.text_muted);
            }
        });
    });
}

fn render_compact_ram_bars(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
) {
    let p = &theme.palette;
    let self_mb = state.self_ram_mb;
    let ogh_mb = stats.total_ram_mb;
    let max_mb = self_mb.max(ogh_mb).max(MIN_SCALE_MB);
    let self_val = format!("{self_mb:.1} MB");
    let ogh_val = if !stats.processes.is_empty() && ogh_mb <= 0.0 {
        state.text("common.unavailable").to_string()
    } else {
        format!("{ogh_mb:.1} MB")
    };
    render_bar_row(ui, theme, state.text("header.self_ram"), &self_val, (self_mb / max_mb) as f32, p.primary);
    ui.add_space(theme.config.spacing.xs);
    render_bar_row(ui, theme, state.text("coexistence.ogh_short"), &ogh_val, (ogh_mb / max_mb) as f32, p.text_muted);
    if ogh_mb > self_mb {
        let saved = ogh_mb - self_mb;
        ui.add_space(theme.config.spacing.xs);
        ui.label(
            RichText::new(format!("{}: {saved:.1} MB", state.text("coexistence.ram_savings")))
                .size(theme.config.typography.caption)
                .color(p.text_muted),
        );
    }
}

fn render_bar_row(
    ui: &mut Ui,
    theme: &ThemeBridge,
    label: &str,
    value_text: &str,
    ratio: f32,
    color: egui::Color32,
) {
    let cap = theme.config.typography.caption;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(cap).color(theme.palette.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value_text).size(cap).monospace().strong());
        });
    });
    progress_bar(ui, theme, ratio, color);
}

fn render_compact_process_list(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
    actions: &mut Vec<UiAction>,
) {
    if stats.processes.is_empty() {
        ui.label(
            RichText::new(state.text("probe.ogh_clean"))
                .size(theme.config.typography.caption)
                .color(theme.palette.text_muted),
        );
        return;
    }
    for (idx, proc_item) in stats.processes.iter().enumerate() {
        if idx > 0 {
            ui.add_space(theme.config.spacing.xs);
        }
        render_compact_process_row(ui, state, theme, proc_item, actions);
    }
}

fn render_compact_process_row(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    proc_item: &CoexistenceProcess,
    actions: &mut Vec<UiAction>,
) {
    let frame = Frame::new()
        .fill(theme.palette.surface)
        .stroke(Stroke::new(theme.config.layout.stroke_width, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8))
        .inner_margin(Margin::symmetric(ROW_PAD_X, ROW_PAD_Y));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            render_process_meta(ui, state, theme, proc_item);
            render_process_end_button(ui, state, theme, proc_item, actions);
        });
    });
}

fn render_process_meta(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    proc_item: &CoexistenceProcess,
) {
    let p = &theme.palette;
    let cap = theme.config.typography.caption;
    let (badge_key, badge_color) = if proc_item.is_conflict {
        ("coexistence.badge_conflict", p.warning)
    } else {
        ("coexistence.badge_passive", p.text_muted)
    };
    let ram = if proc_item.working_set_mb > 0.0 {
        format!("{:.1} MB", proc_item.working_set_mb)
    } else {
        state.text("common.unavailable").to_string()
    };
    let meta = format!("PID {} · {ram} · {}", proc_item.pid, state.text(badge_key));
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add(Label::new(RichText::new(&proc_item.name).size(cap).color(p.text_primary).strong()).truncate())
            .on_hover_text(&proc_item.name);
        ui.add(Label::new(RichText::new(meta).size(cap).monospace().color(badge_color)).truncate());
    });
}

fn render_process_end_button(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    proc_item: &CoexistenceProcess,
    actions: &mut Vec<UiAction>,
) {
    let cap = theme.config.typography.caption;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let lbl = state.text("coexistence.terminate_row");
        let tip = state.text("coexistence.terminate_row_tip");
        let btn = if proc_item.is_conflict {
            danger_action_button(lbl, theme)
        } else {
            Button::new(RichText::new(lbl).size(cap).color(theme.palette.text_primary))
        };
        if ui.add(btn).on_hover_text(tip).clicked() {
            actions.push(UiAction::TerminateOghProcess {
                pid: proc_item.pid,
                name: proc_item.name.clone(),
            });
        }
    });
}

// 5 tema boyunca WCAG AA (>= 4.5:1) kontrast garantili tehlike eylem düğmesi / WCAG AA danger button
fn danger_action_button<'a>(label: &'a str, theme: &ThemeBridge) -> Button<'a> {
    let p = &theme.palette;
    let fill = blend_over(with_alpha(p.danger, ALPHA_PILL_BG), p.card);
    Button::new(RichText::new(label).size(theme.config.typography.caption).color(p.danger).strong())
        .fill(fill)
        .stroke(Stroke::new(theme.config.layout.stroke_width, p.danger))
}

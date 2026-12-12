use egui::{Button, Grid, Label, RichText, ScrollArea, Stroke, Ui};

use crate::model::telemetry::{CoexistenceProcess, CoexistenceStats};
use crate::ui::icons::IconId;
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::{blend_over, with_alpha, ThemeBridge, ALPHA_PILL_BG};
use crate::ui::widgets::status_pill;

const PROCESS_GRID_ID: &str = "omen_ogh_process_table";
const PROCESS_SCROLL_ID: &str = "omen_ogh_process_scroll";
const PROCESS_GRID_COLUMNS: usize = 5;
const PROCESS_NAME_MAX_WIDTH: f32 = 86.0;

// Tespit edilen OGH süreç tablosu ve isteğe bağlı sonlandırma denetimleri / OGH process table card
pub fn render_process_table_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
    actions: &mut Vec<UiAction>,
) {
    theme.card_frame().show(ui, |ui| {
        ui.set_min_height(theme.config.layout.card_min_height);
        ui.set_width(ui.available_width());
        render_table_header(ui, state, theme, stats, actions);
        render_status_summary(ui, state, theme, stats);
        ui.add_space(theme.config.spacing.sm);
        if stats.processes.is_empty() {
            ui.label(
                RichText::new(state.text("probe.ogh_clean")).color(theme.palette.text_muted),
            );
            return;
        }
        ScrollArea::horizontal().id_salt(PROCESS_SCROLL_ID).show(ui, |ui| {
            render_process_grid(ui, state, theme, stats, actions);
        });
    });
}

fn render_table_header(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
    actions: &mut Vec<UiAction>,
) {
    let p = &theme.palette;
    let (pill_icon, pill_key, pill_color) = if stats.conflict_detected {
        (IconId::Alert, "coexistence.status_conflict", p.warning)
    } else {
        (IconId::Shield, "coexistence.status_clean", p.success)
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(state.text("coexistence.table_card"))
                .size(theme.config.typography.heading_md)
                .strong(),
        );
        status_pill(ui, theme, pill_icon, state.text(pill_key), pill_color);
        if stats.conflict_detected {
            let label = state.text("coexistence.terminate_conflicting");
            let tip = state.text("coexistence.terminate_conflicting_tip");
            if ui.add(danger_action_button(label, theme)).on_hover_text(tip).clicked() {
                actions.push(UiAction::TerminateConflictingOgh);
            }
        }
    });
}

fn render_status_summary(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
) {
    let summary = format!(
        "{}: {} · {}: {}",
        state.text("coexistence.summary_conflicts"),
        stats.conflict_count(),
        state.text("coexistence.summary_passive"),
        stats.passive_count()
    );
    ui.label(
        RichText::new(summary)
            .size(theme.config.typography.caption)
            .color(theme.palette.text_muted),
    );
}

fn render_process_grid(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
    actions: &mut Vec<UiAction>,
) {
    let muted = theme.palette.text_muted;
    let cap = theme.config.typography.caption;
    Grid::new(PROCESS_GRID_ID)
        .striped(true)
        .num_columns(PROCESS_GRID_COLUMNS)
        .spacing([theme.config.spacing.xs, theme.config.spacing.sm])
        .show(ui, |ui| {
            ui.label(RichText::new(state.text("coexistence.col_pid")).size(cap).color(muted).strong());
            ui.label(RichText::new(state.text("coexistence.col_process")).size(cap).color(muted).strong());
            ui.label(RichText::new(state.text("coexistence.col_type")).size(cap).color(muted).strong());
            ui.label(RichText::new(state.text("coexistence.col_ram")).size(cap).color(muted).strong());
            ui.label(RichText::new(state.text("coexistence.col_action")).size(cap).color(muted).strong());
            ui.end_row();
            for proc_item in &stats.processes {
                render_process_row(ui, state, theme, proc_item, actions);
            }
        });
}

fn render_process_row(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    proc_item: &CoexistenceProcess,
    actions: &mut Vec<UiAction>,
) {
    let p = &theme.palette;
    let cap = theme.config.typography.caption;
    ui.label(RichText::new(proc_item.pid.to_string()).size(cap).monospace());
    ui.scope(|ui| {
        ui.set_max_width(PROCESS_NAME_MAX_WIDTH);
        ui.add(Label::new(RichText::new(&proc_item.name).size(cap)).truncate())
            .on_hover_text(&proc_item.name);
    });
    if proc_item.is_conflict {
        status_pill(ui, theme, IconId::Alert, state.text("coexistence.badge_conflict"), p.warning);
    } else {
        status_pill(ui, theme, IconId::Shield, state.text("coexistence.badge_passive"), p.secondary);
    }
    let ram_text = if proc_item.working_set_mb > 0.0 {
        format!("{:.1} MB", proc_item.working_set_mb)
    } else {
        state.text("common.unavailable").to_string()
    };
    ui.label(RichText::new(ram_text).size(cap).monospace());
    render_terminate_cell(ui, state, theme, proc_item, actions);
    ui.end_row();
}

fn render_terminate_cell(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    proc_item: &CoexistenceProcess,
    actions: &mut Vec<UiAction>,
) {
    let btn_label = state.text("coexistence.terminate_row");
    let btn_tip = state.text("coexistence.terminate_row_tip");
    let btn = if proc_item.is_conflict {
        danger_action_button(btn_label, theme)
    } else {
        Button::new(
            RichText::new(btn_label)
                .size(theme.config.typography.caption)
                .color(theme.palette.text_primary),
        )
    };
    if ui.add(btn).on_hover_text(btn_tip).clicked() {
        actions.push(UiAction::TerminateOghProcess {
            pid: proc_item.pid,
            name: proc_item.name.clone(),
        });
    }
}

// 5 tema boyunca WCAG AA (>= 4.5:1) kontrast garantili tehlike eylem düğmesi / WCAG AA danger button
fn danger_action_button<'a>(label: &'a str, theme: &ThemeBridge) -> Button<'a> {
    let p = &theme.palette;
    let fill = blend_over(with_alpha(p.danger, ALPHA_PILL_BG), p.card);
    Button::new(RichText::new(label).color(p.danger).strong())
        .fill(fill)
        .stroke(Stroke::new(theme.config.layout.stroke_width, p.danger))
}

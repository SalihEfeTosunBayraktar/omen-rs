use egui::{RichText, Ui};

use crate::config::theme_tokens::LayoutTokens;
use crate::model::telemetry::CoexistenceStats;
use crate::ui::coexistence_table::render_process_table_card;
use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{UiAction, UiState};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::thermal_banners::render_feedback_banner;
use crate::ui::widgets::{progress_bar, state_panel};

const MIN_SCALE_MB: f64 = 1.0;

// Ayarlar içindeki OGH uyumluluk satırı sütun sayısını hesaplar / Computes 2-col OGH row columns
pub fn coexistence_row_columns(available_width: f32, layout: &LayoutTokens) -> usize {
    if available_width >= layout.desktop_grid_breakpoint {
        2
    } else {
        1
    }
}

// Ayarlar içine gömülü yan yana OGH bellek ve süreç bölümü / Embedded 2-col OGH coexistence section
pub fn render_coexistence_section(
    ui: &mut Ui,
    state: &mut UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    render_feedback_banner(ui, state, theme);
    let Some(coexistence) = state.snapshot.as_ref().map(|s| s.coexistence.clone()) else {
        state_panel(
            ui,
            theme,
            IconId::Activity,
            state.text("state.loading"),
            state.text("state.loading_hint"),
            theme.palette.primary,
        );
        return;
    };
    let cols = coexistence_row_columns(ui.available_width(), &theme.config.layout);
    ui.columns(cols, |columns| {
        render_ram_comparison_card(&mut columns[0], state, theme, &coexistence);
        if cols == 1 {
            columns[0].add_space(theme.config.spacing.sm);
        }
        render_process_table_card(&mut columns[1 % cols], state, theme, &coexistence, actions);
    });
}

fn render_ram_comparison_card(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    stats: &CoexistenceStats,
) {
    let p = &theme.palette;
    theme.card_frame().show(ui, |ui| {
        ui.set_min_height(theme.config.layout.card_min_height);
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(tinted_icon(IconId::Memory, theme.config.layout.icon_md, p.primary));
            ui.label(
                RichText::new(state.text("coexistence.ram_card"))
                    .size(theme.config.typography.heading_md)
                    .strong(),
            );
        });
        ui.add_space(theme.config.spacing.sm);
        render_ram_bars(ui, state, theme, stats);
        render_savings_label(ui, state, theme, state.self_ram_mb, stats.total_ram_mb);
    });
}

fn render_ram_bars(ui: &mut Ui, state: &UiState, theme: &ThemeBridge, stats: &CoexistenceStats) {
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
    render_bar_row(ui, theme, state.text("header.self_ram"), &self_val, (self_mb / max_mb) as f32, p.secondary);
    ui.add_space(theme.config.spacing.sm);
    render_bar_row(ui, theme, state.text("probe.ogh_ram_mb"), &ogh_val, (ogh_mb / max_mb) as f32, p.warning);
}

fn render_savings_label(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    self_mb: f64,
    ogh_mb: f64,
) {
    if ogh_mb > self_mb {
        ui.add_space(theme.config.spacing.sm);
        let saved = ogh_mb - self_mb;
        ui.label(
            RichText::new(format!("{}: {saved:.1} MB", state.text("coexistence.ram_savings")))
                .color(theme.palette.success)
                .strong(),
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
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme.palette.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value_text).monospace().strong());
        });
    });
    progress_bar(ui, theme, ratio, color);
}

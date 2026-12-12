use egui::{Button, CornerRadius, RichText, SidePanel, Stroke, TopBottomPanel, Ui, Vec2};

use crate::ui::icons::{tinted_icon, IconId};
use crate::ui::state::{NavTab, UiAction, UiState};
use crate::ui::theme_bridge::{with_alpha, ThemeBridge};

const SIDEBAR_ID: &str = "omen_nav_sidebar";
const COMPACT_NAV_ID: &str = "omen_nav_compact";
pub const SELECTED_BG_ALPHA: u8 = 22;
const SELECTED_BORDER_ALPHA: u8 = 140;
const NAV_ITEM_MIN_HEIGHT: f32 = 34.0;

// Pencere genişliğine göre yan menü veya üst sekme çubuğu çizer / Responsive sidebar or compact tab bar
pub fn render_navigation(
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    let width = ctx.screen_rect().width();
    if width >= theme.config.layout.wide_breakpoint {
        render_sidebar(ctx, state, theme, actions);
    } else {
        render_compact_tabs(ctx, state, theme, actions);
    }
}

fn render_sidebar(
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    SidePanel::left(SIDEBAR_ID)
        .exact_width(theme.config.layout.sidebar_width)
        .resizable(false)
        .frame(theme.surface_frame())
        .show(ctx, |ui| {
            ui.add_space(theme.config.spacing.sm);
            for tab in NavTab::ALL {
                render_sidebar_item(ui, state, theme, tab, actions);
                ui.add_space(theme.config.spacing.xs);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                render_sidebar_footer(ui, state, theme);
            });
        });
}

// Yan menü sekmesi için temiz yerelleştirilmiş etiketi döndürür / Returns clean localized sidebar tab label
pub fn sidebar_tab_label(state: &UiState, tab: NavTab) -> &str {
    state.text(tab_meta(tab).1)
}

// Klavye ile odaklanabilen doğal Button ile gezinme öğesi / Keyboard-focusable native Button item
fn render_sidebar_item(
    ui: &mut Ui,
    state: &UiState,
    theme: &ThemeBridge,
    tab: NavTab,
    actions: &mut Vec<UiAction>,
) {
    let selected = state.active_tab == tab;
    let icon = tab_meta(tab).0;
    let fg = nav_fg_color(theme, selected);
    let label = sidebar_tab_label(state, tab);
    let btn = Button::image_and_text(
        tinted_icon(icon, theme.config.layout.icon_sm, fg),
        RichText::new(label).color(fg).strong(),
    )
    .min_size(Vec2::new(ui.available_width(), NAV_ITEM_MIN_HEIGHT))
    .fill(nav_fill_color(theme, selected))
    .stroke(nav_stroke(theme, selected))
    .corner_radius(CornerRadius::same(theme.config.radii.md as u8));

    if ui.add(btn).clicked() {
        actions.push(UiAction::SelectTab(tab));
    }
}

fn render_compact_tabs(
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
    actions: &mut Vec<UiAction>,
) {
    TopBottomPanel::top(COMPACT_NAV_ID)
        .frame(theme.surface_frame())
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for tab in NavTab::ALL {
                    let selected = state.active_tab == tab;
                    let icon = tab_meta(tab).0;
                    let fg = nav_fg_color(theme, selected);
                    let btn = Button::image_and_text(
                        tinted_icon(icon, theme.config.layout.icon_sm, fg),
                        RichText::new(sidebar_tab_label(state, tab))
                            .size(theme.config.typography.caption)
                            .color(fg)
                            .strong(),
                    )
                    .fill(nav_fill_color(theme, selected))
                    .stroke(nav_stroke(theme, selected))
                    .corner_radius(CornerRadius::same(theme.config.radii.md as u8));
                    if ui.add(btn).clicked() {
                        actions.push(UiAction::SelectTab(tab));
                    }
                }
            });
        });
}

fn render_sidebar_footer(ui: &mut Ui, state: &UiState, theme: &ThemeBridge) {
    ui.add_space(theme.config.spacing.xs);
    ui.label(
        RichText::new(format!("v{}", state.bundle.app.app.version))
            .size(theme.config.typography.caption)
            .color(theme.palette.text_muted),
    );
}

fn nav_fg_color(theme: &ThemeBridge, selected: bool) -> egui::Color32 {
    if selected {
        theme.palette.primary
    } else {
        theme.palette.text_primary
    }
}

fn nav_fill_color(theme: &ThemeBridge, selected: bool) -> egui::Color32 {
    if selected {
        with_alpha(theme.palette.primary, SELECTED_BG_ALPHA)
    } else {
        egui::Color32::TRANSPARENT
    }
}

fn nav_stroke(theme: &ThemeBridge, selected: bool) -> Stroke {
    if selected {
        Stroke::new(
            theme.config.layout.stroke_width,
            with_alpha(theme.palette.primary, SELECTED_BORDER_ALPHA),
        )
    } else {
        Stroke::NONE
    }
}

fn tab_meta(tab: NavTab) -> (IconId, &'static str) {
    match tab {
        NavTab::Dashboard => (IconId::Dashboard, "nav.dashboard"),
        NavTab::Thermal => (IconId::Fan, "nav.fans"),
        NavTab::Settings => (IconId::Settings, "nav.settings"),
    }
}

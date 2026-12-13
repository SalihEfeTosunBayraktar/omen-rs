use std::time::{Duration, Instant};

use egui::{CornerRadius, Id, LayerId, Order, Stroke, StrokeKind};

use crate::config::FlyoutConfig;
use crate::ui::color_utils::parse_hex_color;
use crate::ui::flyout_dismiss::FlyoutDismissGuard;
use crate::ui::flyout_win32::{
    apply_flyout_border_color, apply_flyout_window_style, position_flyout_bottom_right,
    scale_logical_to_physical,
};
use crate::ui::state::UiState;
use crate::ui::theme_bridge::ThemeBridge;

const FLYOUT_BORDER_ID: &str = "omen_flyout_border";

// Açılır pencere dışına 1px tema uyumlu kenarlık çizer / Paints crisp 1px outer flyout border fallback
pub fn paint_flyout_border(ctx: &egui::Context, theme: &ThemeBridge) {
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new(FLYOUT_BORDER_ID)));
    let stroke = Stroke::new(theme.config.layout.stroke_width, theme.palette.border);
    painter.rect_stroke(ctx.screen_rect(), CornerRadius::ZERO, stroke, StrokeKind::Inside);
}

// Açılır pencere Win11 stili, DPI konumlandırma ve odak gizleme denetleyicisi / Flyout shell controller
pub(crate) struct FlyoutShell {
    cfg: FlyoutConfig,
    margin_dp: f32,
    dismiss_guard: FlyoutDismissGuard,
    style_applied: bool,
    screenshot_mode: bool,
}

impl FlyoutShell {
    pub(crate) fn new(state: &UiState) -> Self {
        Self {
            cfg: state.bundle.app.flyout.clone(),
            margin_dp: state.bundle.theme.layout.flyout_margin_px,
            dismiss_guard: FlyoutDismissGuard::new(),
            style_applied: false,
            screenshot_mode: state.screenshot_mode,
        }
    }

    // HWND ilk kez yakalandığında Win11 açılır pencere stili ve sağ alt konumunu uygular / Applies style once
    pub(crate) fn ensure_styled(&mut self, hwnd: isize, state: &UiState, ctx: &egui::Context) -> bool {
        if hwnd == 0 || self.style_applied || self.screenshot_mode {
            return false;
        }
        let _ = apply_flyout_window_style(hwnd, active_border_rgb(state));
        let margin_px = scale_logical_to_physical(self.margin_dp, ctx.pixels_per_point());
        let _ = position_flyout_bottom_right(hwnd, 0, 0, margin_px);
        self.style_applied = true;
        true
    }

    // Tema değişiminde yerel DWM kenarlık rengini tazeler / Re-applies native DWM border color
    pub(crate) fn sync_border_color(&self, hwnd: isize, state: &UiState) {
        if hwnd != 0 && !self.screenshot_mode {
            let _ = apply_flyout_border_color(hwnd, active_border_rgb(state));
        }
    }

    // Dinamik boyut değişiminde alt kenarı görev çubuğunun üstüne sabitler / Re-anchors bottom-right on resize
    pub(crate) fn reposition_for_size(
        &self,
        hwnd: isize,
        ctx: &egui::Context,
        logical_w: f32,
        logical_h: f32,
    ) {
        if hwnd == 0 || self.screenshot_mode {
            return;
        }
        let ppp = ctx.pixels_per_point();
        let width_px = scale_logical_to_physical(logical_w, ppp);
        let height_px = scale_logical_to_physical(logical_h, ppp);
        let margin_px = scale_logical_to_physical(self.margin_dp, ppp);
        let _ = position_flyout_bottom_right(hwnd, width_px, height_px, margin_px);
    }

    // Açılır pencereyi DPI ölçekli fiziksel piksellerle sağ alta konumlar / Anchors flyout on show
    pub(crate) fn position_for_show(&self, hwnd: isize, ctx: &egui::Context) {
        if hwnd == 0 || self.screenshot_mode {
            return;
        }
        let ppp = ctx.pixels_per_point();
        let margin_px = scale_logical_to_physical(self.margin_dp, ppp);
        let rect = ctx.input(|i| i.viewport().outer_rect.or(i.viewport().inner_rect));
        let (width_px, height_px) = rect.map_or((0, 0), |r| {
            (
                scale_logical_to_physical(r.width(), ppp),
                scale_logical_to_physical(r.height(), ppp),
            )
        });
        let _ = position_flyout_bottom_right(hwnd, width_px, height_px, margin_px);
    }

    pub(crate) fn should_suppress_tray_reopen(&self, now: Instant, from_tray_click: bool) -> bool {
        from_tray_click
            && self
                .dismiss_guard
                .should_suppress_tray_reopen(now, self.cfg.reopen_debounce_ms)
    }

    pub(crate) fn on_shown(&mut self, now: Instant) {
        self.dismiss_guard.on_shown(now);
    }

    pub(crate) fn on_hidden(&mut self, now: Instant) {
        self.dismiss_guard.on_hidden(now);
    }

    // Odak kaybı eşiği dolduysa gizleme döndürür; beklemedeyse yeniden boyama planlar / Evaluates blur auto-hide
    pub(crate) fn poll_auto_hide(&mut self, ctx: &egui::Context) -> bool {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let hide = self.dismiss_guard.should_auto_hide(
            focused,
            Instant::now(),
            self.cfg.dismiss_grace_ms,
            self.cfg.unfocused_timeout_ms,
        );
        if !hide && !focused {
            // Bekleme süresi dolunca gecikmeden tekrar kontrol et / Recheck promptly after grace window
            ctx.request_repaint_after(Duration::from_millis(self.cfg.dismiss_grace_ms));
        }
        hide
    }
}

fn active_border_rgb(state: &UiState) -> (u8, u8, u8) {
    let palette = state
        .bundle
        .theme
        .palette_for(&state.bundle.user_settings.theme);
    let color = parse_hex_color(&palette.border);
    (color.r(), color.g(), color.b())
}

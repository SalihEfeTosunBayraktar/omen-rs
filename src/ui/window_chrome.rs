use egui::{
    pos2, Button, Color32, CornerRadius, CursorIcon, Id, LayerId, Order, PointerButton, Pos2,
    Rect, ResizeDirection, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportCommand,
};

use crate::ui::icons::{tinted_icon_with_alt, IconId};
use crate::ui::state::UiState;
use crate::ui::theme_bridge::{with_alpha, ThemeBridge};

const WINDOW_BORDER_ID: &str = "omen_frameless_border";
const TITLEBAR_DRAG_ID: &str = "omen_titlebar_drag";
const CLOSE_HOT_ID: &str = "omen_win_close_hot";
pub const CLOSE_HOVER_BG_ALPHA: u8 = 28;

// Pencerenin ekranı kaplamış olup olmadığını okur / Queries whether viewport is currently maximized
pub fn is_window_maximized(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.viewport().maximized.unwrap_or(false))
}

// İmleç konumuna göre 8 yönlü yeniden boyutlandırma kenarını hesaplar / Pure 8-direction resize hit-test
pub fn detect_resize_direction(pos: Pos2, rect: Rect, margin: f32) -> Option<ResizeDirection> {
    detect_resize_direction_with_top(pos, rect, margin, margin, false)
}

// Üst kenar boşluğu ve ekranı kaplama durumunu gözeten 8 yönlü kenar testi / Resize hit-test with top guard
pub fn detect_resize_direction_with_top(
    pos: Pos2,
    rect: Rect,
    margin: f32,
    top_margin: f32,
    is_maximized: bool,
) -> Option<ResizeDirection> {
    if is_maximized || margin <= 0.0 || top_margin <= 0.0 || !rect.contains(pos) {
        return None;
    }
    let left = (pos.x - rect.min.x) <= margin;
    let right = (rect.max.x - pos.x) <= margin;
    let top = (pos.y - rect.min.y) <= top_margin;
    let bottom = (rect.max.y - pos.y) <= margin;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    }
}

// Yeniden boyutlandırma yönünü işletim sistemi imlecine eşler / Maps resize direction to OS cursor icon
pub fn resize_cursor_icon(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    }
}

// Çerçevesiz pencerede 8 yönlü kenar sürükleme ve imleç değişimini yönetir / Handles frameless edge resize
pub fn handle_window_resize(ctx: &egui::Context, theme: &ThemeBridge) {
    let maximized = is_window_maximized(ctx);
    let pos = ctx.input(|input| input.pointer.hover_pos());
    let Some(pos) = pos else {
        return;
    };
    let layout = &theme.config.layout;
    let dir = detect_resize_direction_with_top(
        pos,
        ctx.screen_rect(),
        layout.resize_border_px,
        layout.top_resize_border_px,
        maximized,
    );
    let Some(dir) = dir else {
        return;
    };
    ctx.set_cursor_icon(resize_cursor_icon(dir));
    if ctx.input(|input| input.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

// Ekranı kaplamamış çerçevesiz pencereye 1px dış kenarlık çizer / Paints crisp 1px outer viewport border
pub fn paint_window_border(ctx: &egui::Context, theme: &ThemeBridge) {
    if is_window_maximized(ctx) {
        return;
    }
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new(WINDOW_BORDER_ID)));
    let stroke = Stroke::new(theme.config.layout.stroke_width, theme.palette.border);
    painter.rect_stroke(ctx.screen_rect(), CornerRadius::ZERO, stroke, StrokeKind::Inside);
}

// Başlık çubuğu boş/marka alanında sürükleme ve çift tıkla büyütme işler / Handles titlebar drag & double-click
pub fn handle_titlebar_drag(ui: &mut Ui, ctx: &egui::Context, drag_rect: Rect) {
    if drag_rect.width() <= 0.0 || drag_rect.height() <= 0.0 {
        return;
    }
    let resp = ui.interact(
        drag_rect,
        ui.id().with(TITLEBAR_DRAG_ID),
        Sense::click_and_drag(),
    );
    if resp.double_clicked() {
        let maximized = is_window_maximized(ctx);
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if resp.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

// Pencere düğmeleri ile araç çubuğu arasına ince dikey çizgi çizer / Paints subtle vertical hairline divider
pub fn paint_chrome_divider(ui: &mut Ui, theme: &ThemeBridge) {
    let size = Vec2::new(theme.config.spacing.sm, theme.config.layout.icon_md);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [pos2(x, rect.min.y), pos2(x, rect.max.y)],
        Stroke::new(theme.config.layout.stroke_width, theme.palette.border),
    );
}

// Sağdan sola yerleşimde kapat, büyüt/geri yükle ve küçült düğmelerini çizer / Renders RTL window control buttons
pub fn render_window_controls(
    ui: &mut Ui,
    ctx: &egui::Context,
    state: &UiState,
    theme: &ThemeBridge,
) {
    let maximized = is_window_maximized(ctx);
    let close_tip = icon_a11y_text(state, IconId::WinClose);
    if render_chrome_button(ui, theme, IconId::WinClose, close_tip, true) {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    let max_icon = if maximized {
        IconId::WinRestore
    } else {
        IconId::WinMaximize
    };
    let max_tip = icon_a11y_text(state, max_icon);
    if render_chrome_button(ui, theme, max_icon, max_tip, false) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    let min_tip = icon_a11y_text(state, IconId::WinMinimize);
    if render_chrome_button(ui, theme, IconId::WinMinimize, min_tip, false) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
}

fn icon_a11y_text(state: &UiState, icon: IconId) -> &str {
    icon.a11y_key()
        .map_or(icon.alt_label(), |key| state.text(key))
}

fn render_chrome_button(
    ui: &mut Ui,
    theme: &ThemeBridge,
    icon: IconId,
    tooltip: &str,
    is_danger: bool,
) -> bool {
    let layout = &theme.config.layout;
    let p = &theme.palette;
    let close_id = Id::new(CLOSE_HOT_ID);
    let hot_danger = is_danger && ui.ctx().data(|d| d.get_temp::<bool>(close_id).unwrap_or(false));
    let tint = if hot_danger { p.danger } else { p.text_primary };
    let img = tinted_icon_with_alt(icon, layout.win_ctrl_icon, tint, tooltip);
    let btn = Button::image(img)
        .min_size(Vec2::new(layout.win_ctrl_width, layout.win_ctrl_height))
        .corner_radius(CornerRadius::same(theme.config.radii.sm as u8));

    let resp = ui
        .scope(|ui| {
            apply_chrome_button_visuals(ui, theme, is_danger);
            ui.add(btn).on_hover_text(tooltip)
        })
        .inner;
    if is_danger {
        let is_hot = resp.hovered() || resp.has_focus();
        ui.ctx().data_mut(|d| d.insert_temp(close_id, is_hot));
    }
    resp.clicked()
}

fn apply_chrome_button_visuals(ui: &mut Ui, theme: &ThemeBridge, is_danger: bool) {
    let p = &theme.palette;
    let stroke_w = theme.config.layout.stroke_width;
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_fill = Color32::TRANSPARENT;
    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    widgets.inactive.bg_stroke = Stroke::NONE;
    if is_danger {
        let danger_bg = with_alpha(p.danger, CLOSE_HOVER_BG_ALPHA);
        let danger_stroke = Stroke::new(stroke_w, p.danger);
        widgets.hovered.bg_fill = danger_bg;
        widgets.hovered.weak_bg_fill = danger_bg;
        widgets.hovered.bg_stroke = danger_stroke;
        widgets.active.bg_fill = danger_bg;
        widgets.active.weak_bg_fill = danger_bg;
        widgets.active.bg_stroke = danger_stroke;
    }
}

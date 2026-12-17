use crate::model::hardware::{FanMode, ThermalProfile};
use crate::ui::format::{self, Banner};
use crate::ui::geometry::{value_ratio, RectF};
use crate::ui::icons;
use crate::ui::items::{Align, FanAxis, HitTarget, Kind, TextStyle, Tone};
use crate::ui::layout::{build_header, Builder};
use crate::ui::layout_curve;
use crate::ui::layout_keyboard;
use crate::ui::state::UiState;

pub const THERMAL_PROFILES: [ThermalProfile; 4] =
    [ThermalProfile::Quiet, ThermalProfile::Balanced, ThermalProfile::Cool, ThermalProfile::Performance];

const LOADING_HEIGHT: f32 = 120.0;
const BANNER_BUTTON_W: f32 = 76.0;

// Hardware writes are possible only elevated and outside safe mode; screenshots preview them enabled
pub fn is_writable(state: &UiState) -> bool {
    state.screenshot_mode || (state.elevated && !state.is_safe_mode())
}

pub fn build(b: &mut Builder<'_>, state: &UiState) {
    build_header(b, state);
    b.gap();
    let Some(snap) = state.snapshot.as_ref() else {
        let rect = b.take(LOADING_HEIGHT);
        b.text(rect, state.text("state.loading"), TextStyle::Body, Tone::Muted, Align::Center);
        return;
    };
    build_telemetry(b, &format::telemetry_metrics(state, snap));
    b.gap();
    if let Some(banner) = format::active_banner(state).filter(|_| !state.screenshot_mode) {
        build_banner(b, state, banner);
        b.gap();
    }
    let writable = is_writable(state);
    let labels = ["flyout.mode_auto", "flyout.mode_manual", "flyout.mode_curve", "flyout.mode_max"]
        .map(|k| state.text(k));
    b.segmented(&labels, format::fan_mode_index(state.active_fan_mode), HitTarget::FanMode, writable);
    b.gap();
    match state.active_fan_mode {
        FanMode::Auto => build_auto(b, state, writable),
        FanMode::Manual { .. } => build_manual(b, state, writable),
        FanMode::Curve { .. } => layout_curve::build(b, state, writable),
        FanMode::MaxFan => build_max(b, state),
    }
    build_footer(b, state, writable);
}

fn build_telemetry(b: &mut Builder<'_>, metrics: &[format::Metric; 4]) {
    let card = b.take(b.t.telemetry_height);
    b.push(card, Kind::Card);
    let inner = card.inset(10.0, 8.0);
    let col_w = inner.width() / metrics.len() as f32;
    let third = inner.height() / 3.0;
    for (idx, m) in metrics.iter().enumerate() {
        let x = inner.left + col_w * idx as f32;
        let row = |i: f32| RectF::from_xywh(x, inner.top + third * i, col_w, third);
        b.text(row(0.0), &m.label, TextStyle::Caption, Tone::Muted, Align::Left);
        b.text(row(1.0), &m.value, TextStyle::Value, Tone::Primary, Align::Left);
        b.text(row(2.0), &m.sub, TextStyle::Caption, Tone::Muted, Align::Left);
    }
}

fn build_banner(b: &mut Builder<'_>, state: &UiState, banner: Banner) {
    let rect = b.take(b.t.banner_height);
    let (tone, text) = match &banner {
        Banner::Guard(t) | Banner::Error(t) => (Tone::Danger, t),
        Banner::OghConfirm(t) | Banner::NonAdmin(t) => (Tone::Warning, t),
    };
    b.push(rect, Kind::Banner(tone));
    let inner = rect.inset(10.0, 0.0);
    let mut text_right = inner.right;
    match banner {
        Banner::OghConfirm(_) => {
            let cancel = RectF::from_xywh(inner.right - BANNER_BUTTON_W, inner.top + 5.0, BANNER_BUTTON_W, inner.height() - 10.0);
            let apply = RectF::from_xywh(cancel.left - BANNER_BUTTON_W - 6.0, cancel.top, BANNER_BUTTON_W, cancel.height());
            let btn = |key: &str, tone| Kind::TextButton { text: state.text(key).to_string(), tone };
            b.push_hit(apply, btn("thermal.ogh_confirm_apply", Tone::Accent), HitTarget::OghConfirm, true);
            b.push_hit(cancel, btn("thermal.ogh_confirm_cancel", Tone::Primary), HitTarget::OghCancel, true);
            text_right = apply.left - 6.0;
        }
        Banner::Error(_) => {
            text_right = b.icon_button(inner.right + 4.0, inner, icons::CANCEL, HitTarget::DismissFeedback).left;
        }
        Banner::Guard(_) | Banner::NonAdmin(_) => {}
    }
    let text_rect = RectF { right: text_right, ..inner };
    b.text(text_rect, text, TextStyle::Caption, tone, Align::Left);
}

fn build_auto(b: &mut Builder<'_>, state: &UiState, writable: bool) {
    b.caption(state.text("thermal.profile_card"));
    let labels = ["thermal.quiet", "thermal.balanced", "thermal.cool", "thermal.performance"].map(|k| state.text(k));
    let selected = THERMAL_PROFILES.iter().position(|p| *p == state.selected_profile).unwrap_or(1);
    b.segmented(&labels, selected, HitTarget::ThermalProfile, writable);
}

fn build_manual(b: &mut Builder<'_>, state: &UiState, writable: bool) {
    let row = b.caption(state.text("flyout.fan_speed"));
    let toggle = b.toggle_rect(row.right, row);
    let label_w = (b.measure)(state.text("flyout.link_fans"), TextStyle::Caption);
    b.text(RectF::from_xywh(toggle.left - label_w - 8.0, row.top, label_w, row.height()), state.text("flyout.link_fans"), TextStyle::Caption, Tone::Muted, Align::Right);
    b.push_hit(toggle, Kind::Toggle { on: state.link_manual_fans }, HitTarget::LinkFans, writable);
    let (min, max) = state.fan_bounds();
    slider_row(b, state, FanAxis::Cpu, (state.manual_cpu_level, min, max), writable);
    slider_row(b, state, FanAxis::Gpu, (state.manual_gpu_level, min, max), writable);
}

fn slider_row(b: &mut Builder<'_>, state: &UiState, axis: FanAxis, (level, min, max): (u8, u8, u8), writable: bool) {
    let key = match axis {
        FanAxis::Cpu => "flyout.cpu_fan",
        FanAxis::Gpu => "flyout.gpu_fan",
    };
    let label = b.take(20.0);
    b.text(label, state.text(key), TextStyle::Body, Tone::Primary, Align::Left);
    let rpm = format!("~{} {}", format::estimated_rpm(state, level), state.text("flyout.rpm"));
    b.text(label, &rpm, TextStyle::Caption, Tone::Muted, Align::Right);
    let slider = b.take(b.t.slider_height);
    b.push_hit(slider, Kind::Slider { ratio: value_ratio(level, min, max) }, HitTarget::FanSlider(axis), writable);
}

fn build_max(b: &mut Builder<'_>, state: &UiState) {
    let row = b.take(b.t.row_height);
    b.text(row, state.text("fan.mode_max"), TextStyle::Body, Tone::Primary, Align::Left);
    b.text(row, &format::max_fan_readout(state), TextStyle::Caption, Tone::Muted, Align::Right);
}

fn build_footer(b: &mut Builder<'_>, state: &UiState, writable: bool) {
    b.gap();
    let line = b.take(1.0);
    b.push(line, Kind::Hairline);
    b.y += 4.0;
    let row = b.take(b.t.row_height);
    let colors = state.keyboard_colors();
    if let Some(on) = format::backlight_on(state) {
        let toggle = b.toggle_rect(row.left + b.t.toggle_width, row);
        b.push_hit(toggle, Kind::Toggle { on }, HitTarget::Backlight, writable);
        let text = state.text("flyout.backlight");
        let width = (b.measure)(text, TextStyle::Body);
        let label = RectF::from_xywh(toggle.right + 8.0, row.top, width, row.height());
        b.text(label, text, TextStyle::Body, Tone::Primary, Align::Left);
        if colors.is_some() {
            let glyph = if state.keyboard_ui.expanded { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN };
            let chevron = RectF::from_xywh(label.right + 4.0, row.top, row.height(), row.height());
            b.push_hit(chevron, Kind::IconButton { glyph, active: false, tone: Tone::Muted }, HitTarget::KeyboardPanel, true);
        }
    }
    if let Some((text, low)) = format::battery_text(state) {
        let tone = if low { Tone::Warning } else { Tone::Muted };
        b.text(row, &text, TextStyle::Caption, tone, Align::Right);
    }
    if let Some(colors) = colors.filter(|_| state.keyboard_ui.expanded) {
        layout_keyboard::build(b, state, &colors, writable);
    }
}

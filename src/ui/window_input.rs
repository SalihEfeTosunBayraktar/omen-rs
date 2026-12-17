use windows::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_ESCAPE, VK_RETURN};

use crate::model::fan_curve::FanCurvePresetId;
use crate::service::curve_evaluator::adjust_point_monotonic;
use crate::ui::actions::{NavTab, UiAction};
use crate::ui::curve_plot::CurvePlot;
use crate::ui::geometry::x_to_value;
use crate::ui::input_actions::{click_actions, confirm_profile_edit, set_manual_level};
use crate::ui::items::HitTarget;
use crate::ui::window::{DeferredWinAction, Drag, FlyoutApp};

const MAX_PROFILE_NAME_CHARS: usize = 32;

impl FlyoutApp {
    pub fn on_left_down(&mut self, x: f32, y: f32) -> DeferredWinAction {
        match self.layout.hit_test(x, y) {
            Some(HitTarget::FanSlider(axis)) => {
                self.drag = Some(Drag::Slider(axis));
                self.update_drag(x, y);
                self.relayout();
                DeferredWinAction::SetCapture
            }
            Some(HitTarget::KeyboardBrightness) => {
                self.drag = Some(Drag::Brightness);
                self.update_drag(x, y);
                self.relayout();
                DeferredWinAction::SetCapture
            }
            Some(HitTarget::CurveCanvas) => self.start_curve_drag(x, y),
            Some(target) => {
                let actions = click_actions(&mut self.state, target);
                self.dispatch(actions)
            }
            None => DeferredWinAction::None,
        }
    }

    fn start_curve_drag(&mut self, x: f32, y: f32) -> DeferredWinAction {
        let Some(plot) = self.curve_plot() else { return DeferredWinAction::None };
        let hit = self.state.bundle.theme.layout.curve_hit_radius;
        let node = plot.nearest_node(&self.state.fan_curve.points, x, y, hit);
        self.state.dragging_curve_point = node;
        if node.is_none() {
            return DeferredWinAction::None;
        }
        self.drag = Some(Drag::Curve);
        DeferredWinAction::SetCapture
    }

    fn curve_plot(&self) -> Option<CurvePlot> {
        let canvas = self.layout.rect_of(HitTarget::CurveCanvas)?;
        Some(CurvePlot::new(canvas, &self.state.bundle.theme.layout, &self.state.bundle.app.fan_curve))
    }

    fn update_drag(&mut self, x: f32, y: f32) {
        match self.drag {
            Some(Drag::Slider(axis)) => {
                let Some(track) = self.layout.rect_of(HitTarget::FanSlider(axis)) else { return };
                let (min, max) = self.state.fan_bounds();
                set_manual_level(&mut self.state, axis, x_to_value(track, x, min, max));
            }
            Some(Drag::Brightness) => {
                let Some(track) = self.layout.rect_of(HitTarget::KeyboardBrightness) else { return };
                let min = self.state.bundle.app.keyboard.min_brightness;
                self.state.set_keyboard_brightness(x_to_value(track, x, min, 100));
            }
            Some(Drag::Curve) => {
                let (Some(plot), Some(idx)) = (self.curve_plot(), self.state.dragging_curve_point) else { return };
                let cfg = &self.state.bundle.app.fan_curve;
                let (lo, hi) = (cfg.min_speed_pct, cfg.max_speed_pct);
                adjust_point_monotonic(&mut self.state.fan_curve.points, idx, plot.y_to_pct(y), lo, hi);
                self.state.fan_curve.preset = FanCurvePresetId::Custom;
            }
            None => {}
        }
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) -> DeferredWinAction {
        if self.drag.is_some() {
            self.update_drag(x, y);
            return self.after_change();
        }
        let hover = self.layout.hit_test(x, y);
        if hover == self.hover {
            return DeferredWinAction::None;
        }
        self.hover = hover;
        DeferredWinAction::Invalidate
    }

    pub fn on_mouse_leave(&mut self) -> DeferredWinAction {
        self.tracking_leave = false;
        if self.hover.take().is_some() { DeferredWinAction::Invalidate } else { DeferredWinAction::None }
    }

    // Commits a drag: manual levels are written once on release, curve edits are saved and applied
    pub fn on_left_up(&mut self) -> DeferredWinAction {
        let action = match self.drag.take() {
            Some(Drag::Slider(_)) => Some(UiAction::ApplyFanManual {
                cpu_level: self.state.manual_cpu_level,
                gpu_level: self.state.manual_gpu_level,
            }),
            Some(Drag::Brightness) => Some(UiAction::ApplyKeyboardLighting),
            Some(Drag::Curve) => {
                self.state.dragging_curve_point = None;
                Some(UiAction::CurveEdited)
            }
            None => None,
        };
        let follow = self.dispatch(action.into_iter().collect());
        if follow == DeferredWinAction::Destroy { follow } else { DeferredWinAction::ReleaseCapture }
    }

    pub fn on_key_down(&mut self, vk: u16) -> DeferredWinAction {
        let editing = self.state.profile_ui.is_editing();
        match vk {
            v if v == VK_ESCAPE.0 && editing => {
                self.state.profile_ui.cancel_editing();
                self.after_change()
            }
            v if v == VK_ESCAPE.0 && self.state.active_tab == NavTab::Settings => self.dispatch(vec![UiAction::SelectTab(NavTab::Main)]),
            v if v == VK_ESCAPE.0 => self.hide(),
            v if v == VK_RETURN.0 && editing => {
                let action = confirm_profile_edit(&mut self.state);
                self.dispatch(action.into_iter().collect())
            }
            v if v == VK_BACK.0 && editing => {
                self.edit_buffer().pop();
                self.after_change()
            }
            _ => DeferredWinAction::None,
        }
    }

    pub fn on_char(&mut self, ch: char) -> DeferredWinAction {
        if !self.state.profile_ui.is_editing() || ch.is_control() {
            return DeferredWinAction::None;
        }
        let buffer = self.edit_buffer();
        if buffer.chars().count() < MAX_PROFILE_NAME_CHARS {
            buffer.push(ch);
        }
        self.after_change()
    }

    fn edit_buffer(&mut self) -> &mut String {
        let ui = &mut self.state.profile_ui;
        if ui.creating { &mut ui.new_name } else { &mut ui.rename_input }
    }
}

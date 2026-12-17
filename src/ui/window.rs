use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;

use crate::backend::memory::trim_working_set;
use crate::service::AutostartService;
use crate::ui::actions::UiAction;
use crate::ui::app_actions::dispatch_ui_actions;
use crate::ui::color::Palette;
use crate::ui::input_actions::tray_write_allowed;
use crate::ui::items::{FanAxis, HitTarget, Layout};
use crate::ui::layout::compute_layout;
use crate::ui::renderer::{FrameInput, RenderOutcome, Renderer};
use crate::ui::screenshot::save_png;
use crate::ui::state::UiState;
use crate::ui::tray::{format_tooltip, TrayIcon};
use crate::ui::window_win32::apply_dark_mode;
use crate::ui::worker::WorkerHandle;

// Win32 side effects decided while the app is borrowed, executed after the borrow ends
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeferredWinAction {
    None,
    Invalidate,
    SetCapture,
    ReleaseCapture,
    Resize,
    Show,
    Hide,
    ContextMenu,
    Destroy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drag {
    Slider(FanAxis),
    Brightness,
    Curve,
}

// Offscreen capture requested with --screenshot: rendered after enough live snapshots arrived
pub struct ScreenshotJob {
    pub path: PathBuf,
    pub snapshots_left: u32,
}

pub struct FlyoutApp {
    pub hwnd: HWND,
    pub state: UiState,
    pub worker: WorkerHandle,
    pub autostart: Option<AutostartService>,
    pub renderer: Renderer,
    pub tray: Option<TrayIcon>,
    pub tray_retry_attempt: u32,
    pub palette: Palette,
    pub layout: Layout,
    pub visible: bool,
    pub hover: Option<HitTarget>,
    pub drag: Option<Drag>,
    pub tracking_leave: bool,
    pub size_px: (u32, u32),
    pub dpi: f32,
    pub last_hide: Option<Instant>,
    pub paint_failures: u32,
    pub screenshot: Option<ScreenshotJob>,
    pub startup_trimmed: bool,
}

impl FlyoutApp {
    // Rebuilds palette (if the theme changed) and layout; true when the flyout size changed
    pub fn relayout(&mut self) -> bool {
        if self.state.theme_dirty {
            let theme_id = self.state.active_theme_id().to_string();
            self.palette = Palette::from_theme(self.state.bundle.theme.palette_for(&theme_id));
            apply_dark_mode(self.hwnd, self.palette.is_dark);
            self.state.theme_dirty = false;
        }
        let renderer = &self.renderer;
        let next = compute_layout(&self.state, &|text, style| renderer.measure(text, style));
        let resized = (next.width, next.height) != (self.layout.width, self.layout.height);
        self.layout = next;
        resized
    }

    // Visible flyout: repaint, or resize first when the content height changed
    pub fn after_change(&mut self) -> DeferredWinAction {
        if !self.visible {
            return DeferredWinAction::None;
        }
        if self.relayout() { DeferredWinAction::Resize } else { DeferredWinAction::Invalidate }
    }

    pub fn dispatch(&mut self, actions: Vec<UiAction>) -> DeferredWinAction {
        if actions.is_empty() {
            return self.after_change();
        }
        if dispatch_ui_actions(&mut self.state, &self.worker, self.autostart.as_ref(), actions) {
            return DeferredWinAction::Destroy;
        }
        self.after_change()
    }

    pub fn handle_state_updated(&mut self) -> DeferredWinAction {
        let mut got_snapshot = false;
        while let Some(event) = self.worker.try_recv() {
            got_snapshot |= matches!(event, crate::service::worker::WorkerEvent::Snapshot(_));
            self.state.ingest_event(event);
        }
        if let Some(tray) = self.tray.as_mut() {
            tray.update_tooltip(&format_tooltip(&self.state));
        }
        if got_snapshot && self.screenshot.is_some() {
            return self.advance_screenshot();
        }
        // A hidden logon start releases its startup working set once the first snapshot is in
        let startup = [self.state.backlight_startup_command(), self.state.keyboard_startup_command()];
        startup.into_iter().flatten().for_each(|cmd| self.worker.send(cmd));
        if got_snapshot && !self.visible && !self.startup_trimmed {
            self.startup_trimmed = true;
            trim_working_set();
        }
        self.after_change()
    }

    fn advance_screenshot(&mut self) -> DeferredWinAction {
        let Some(job) = self.screenshot.as_mut() else { return DeferredWinAction::None };
        job.snapshots_left = job.snapshots_left.saturating_sub(1);
        if job.snapshots_left > 0 {
            return DeferredWinAction::None;
        }
        let path = job.path.clone();
        self.relayout();
        let input = FrameInput { layout: &self.layout, state: &self.state, palette: &self.palette, hover: None };
        if let Err(err) = save_png(&self.renderer, &input, &path) {
            eprintln!("screenshot failed: {err}");
        }
        DeferredWinAction::Destroy
    }

    // Fan writes from the tray menu; a blocked write (safe mode, non-admin, OGH confirm) opens the flyout
    pub fn tray_write(&mut self, action: UiAction) -> DeferredWinAction {
        let follow = if tray_write_allowed(&mut self.state) { self.dispatch(vec![action]) } else { self.after_change() };
        let blocked = self.state.feedback.as_ref().is_some_and(|f| f.is_error) || self.state.pending_ogh_action.is_some();
        if blocked && !self.visible { self.toggle_flyout() } else { follow }
    }

    pub fn toggle_flyout(&mut self) -> DeferredWinAction {
        if self.visible {
            return self.hide();
        }
        let guard = Duration::from_millis(self.state.bundle.app.shell.toggle_guard_ms);
        if self.last_hide.is_some_and(|t| t.elapsed() < guard) {
            return DeferredWinAction::None;
        }
        self.relayout();
        self.visible = true;
        DeferredWinAction::Show
    }

    pub fn hide(&mut self) -> DeferredWinAction {
        self.visible = false;
        self.last_hide = Some(Instant::now());
        self.hover = None;
        self.drag = None;
        self.state.profile_ui.cancel_editing();
        if self.state.bundle.app.shell.trim_on_hide {
            trim_working_set();
        }
        DeferredWinAction::Hide
    }

    pub fn apply_resized(&mut self, width_px: u32, height_px: u32, dpi: f32) {
        self.size_px = (width_px, height_px);
        self.dpi = dpi;
        self.renderer.resize(width_px, height_px, dpi);
    }

    // Paints the current frame; true asks the window to invalidate again (device lost, transient failure)
    pub fn paint(&mut self) -> bool {
        if !self.visible {
            return false;
        }
        let input = FrameInput { layout: &self.layout, state: &self.state, palette: &self.palette, hover: self.hover };
        let outcome = self.renderer.render(self.hwnd, self.size_px, self.dpi, &input);
        let retry_max = self.state.bundle.app.shell.paint_retry_max;
        match outcome {
            Ok(RenderOutcome::Done) => {
                self.paint_failures = 0;
                false
            }
            Ok(RenderOutcome::Redraw) | Err(_) => {
                self.paint_failures += 1;
                self.paint_failures <= retry_max
            }
        }
    }
}

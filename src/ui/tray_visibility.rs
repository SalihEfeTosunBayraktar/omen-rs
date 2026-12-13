use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use egui::ViewportCommand;

use crate::config::MemoryConfig;
use crate::hardware::memory::{trim_working_set, MemoryTrimScheduler};
use crate::ui::flyout_shell::FlyoutShell;
use crate::ui::state::{UiState, WorkerCommand, WorkerHandle};
#[cfg(windows)]
use crate::ui::tray_win32_wake::{
    find_main_window_hwnd, force_window_frame_refresh, hide_main_window, wake_main_window,
};

// Pencere görünürlüğü, WGL yeniden çizim patlaması ve bellek kırpma yöneticisi / Window visibility controller
pub(crate) struct WindowVisibility {
    main_hwnd: Arc<AtomicIsize>,
    window_hidden: Arc<AtomicBool>,
    trim_scheduler: MemoryTrimScheduler,
    memory_cfg: MemoryConfig,
    flyout: FlyoutShell,
    force_redraw_frames: u8,
    force_exit: bool,
}

impl WindowVisibility {
    pub(crate) fn new(state: &UiState) -> Self {
        Self {
            main_hwnd: Arc::new(AtomicIsize::new(resolve_main_hwnd(state))),
            window_hidden: Arc::new(AtomicBool::new(false)),
            trim_scheduler: MemoryTrimScheduler::new(Instant::now()),
            memory_cfg: state.bundle.app.memory.clone(),
            flyout: FlyoutShell::new(state),
            force_redraw_frames: 0,
            force_exit: false,
        }
    }

    pub(crate) fn shared_refs(&self) -> (Arc<AtomicIsize>, Arc<AtomicBool>) {
        (Arc::clone(&self.main_hwnd), Arc::clone(&self.window_hidden))
    }

    pub(crate) fn main_hwnd(&self) -> isize {
        self.main_hwnd.load(Ordering::Relaxed)
    }

    pub(crate) fn is_hidden(&self) -> bool {
        self.window_hidden.load(Ordering::Relaxed)
    }

    pub(crate) fn is_force_exit(&self) -> bool {
        self.force_exit
    }

    pub(crate) fn hidden_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.window_hidden)
    }

    pub(crate) fn force_redraw_frames_remaining(&self) -> u8 {
        self.force_redraw_frames
    }

    // Ana HWND'yi yakalar ve ilk seferde Win11 açılır pencere stili ile konumunu uygular / Resolves HWND & styles
    pub(crate) fn ensure_main_hwnd(&mut self, state: &UiState, ctx: &egui::Context) {
        let mut hwnd = self.main_hwnd.load(Ordering::Relaxed);
        if hwnd == 0 {
            hwnd = resolve_main_hwnd(state);
            if hwnd != 0 {
                self.main_hwnd.store(hwnd, Ordering::Relaxed);
                if self.is_hidden() {
                    #[cfg(windows)]
                    let _ = hide_main_window(hwnd);
                }
            }
        }
        if self.flyout.ensure_styled(hwnd, state, ctx) && self.is_hidden() {
            #[cfg(windows)]
            let _ = hide_main_window(hwnd);
        }
    }

    pub(crate) fn sync_border_color(&self, state: &UiState) {
        self.flyout.sync_border_color(self.main_hwnd(), state);
    }

    pub(crate) fn reposition_flyout(&self, ctx: &egui::Context, logical_w: f32, logical_h: f32) {
        self.flyout
            .reposition_for_size(self.main_hwnd(), ctx, logical_w, logical_h);
    }

    // Açılış görünürlüğünü uygular ve görünürse yeniden çizim patlaması kurar / Applies initial visibility
    pub(crate) fn apply_initial_visibility(
        &mut self,
        ctx: &egui::Context,
        start_hidden: bool,
        icon_registered: bool,
    ) -> bool {
        if start_hidden && icon_registered {
            self.window_hidden.store(true, Ordering::Relaxed);
            self.force_redraw_frames = 0;
            #[cfg(windows)]
            let _ = hide_main_window(self.main_hwnd());
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            if self.trim_scheduler.on_window_hidden(Instant::now(), &self.memory_cfg) {
                let _ = trim_working_set();
            }
            return true;
        }
        if start_hidden {
            // Tepsi simgesi kaydedilemediyse pencere görünür kalır / Never strand window without tray
            self.window_hidden.store(false, Ordering::Relaxed);
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        self.flyout.on_shown(Instant::now());
        self.arm_restore_redraw();
        ctx.request_repaint();
        false
    }

    // Görünür geçiş sonrası tüm WGL arka tamponlarını boyamak için bir kare tüketir / Consumes redraw frame
    pub(crate) fn consume_force_redraw_frame(&mut self) -> bool {
        if self.force_redraw_frames == 0 {
            return false;
        }
        let is_first = self.force_redraw_frames == self.memory_cfg.restore_redraw_frames;
        self.force_redraw_frames -= 1;
        if is_first {
            #[cfg(windows)]
            let _ = force_window_frame_refresh(self.main_hwnd());
        }
        true
    }

    pub(crate) fn maybe_trim_startup(&mut self) {
        if self.trim_scheduler.should_trim_startup(Instant::now(), &self.memory_cfg) {
            let _ = trim_working_set();
        }
    }

    // Açılır pencereyi sağ altta konumlayarak gösterir; tepsi tıklama sıçramasını bastırır / Shows flyout
    pub(crate) fn show_window(
        &mut self,
        ctx: &egui::Context,
        worker: &WorkerHandle,
        from_tray_click: bool,
    ) {
        let now = Instant::now();
        if self.flyout.should_suppress_tray_reopen(now, from_tray_click) {
            return;
        }
        self.window_hidden.store(false, Ordering::Relaxed);
        worker.set_window_hidden(false);
        self.flyout.position_for_show(self.main_hwnd(), ctx);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        #[cfg(windows)]
        let _ = wake_main_window(self.main_hwnd(), true);
        self.flyout.on_shown(now);
        self.arm_restore_redraw();
        ctx.request_repaint();
        worker.send(WorkerCommand::RefreshNow);
    }

    pub(crate) fn hide_window(&mut self, ctx: &egui::Context, worker: &WorkerHandle) {
        let now = Instant::now();
        self.window_hidden.store(true, Ordering::Relaxed);
        self.force_redraw_frames = 0;
        self.flyout.on_hidden(now);
        worker.set_window_hidden(true);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        if self.trim_scheduler.on_window_hidden(now, &self.memory_cfg) {
            let _ = trim_working_set();
        }
    }

    // Odak kaybında açılır pencereyi otomatik gizler / Auto-hides flyout on focus loss
    pub(crate) fn handle_flyout_auto_hide(
        &mut self,
        ctx: &egui::Context,
        worker: &WorkerHandle,
        icon_registered: bool,
        screenshot_mode: bool,
    ) {
        if screenshot_mode || self.is_hidden() || !icon_registered {
            return;
        }
        if self.flyout.poll_auto_hide(ctx) {
            self.hide_window(ctx, worker);
        }
    }

    pub(crate) fn rehide_after_background_wake(&self, ctx: &egui::Context) {
        #[cfg(windows)]
        let _ = hide_main_window(self.main_hwnd());
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }

    pub(crate) fn request_exit(&mut self, ctx: &egui::Context, worker: &WorkerHandle) {
        self.force_exit = true;
        self.window_hidden.store(false, Ordering::Relaxed);
        self.force_redraw_frames = 0;
        worker.set_window_hidden(false);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn arm_restore_redraw(&mut self) {
        self.force_redraw_frames = self.memory_cfg.restore_redraw_frames;
    }
}

fn resolve_main_hwnd(state: &UiState) -> isize {
    #[cfg(windows)]
    {
        find_main_window_hwnd(state.text("app.title"))
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        0
    }
}

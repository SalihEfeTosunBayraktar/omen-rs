use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use egui::ViewportCommand;

use crate::config::MemoryConfig;
use crate::hardware::memory::{trim_working_set, MemoryTrimScheduler};
use crate::ui::flyout_shell::FlyoutShell;
use crate::ui::hide_settle::{
    hide_viewport_and_settle, is_window_foreground, yield_focus_before_hide, HideSettleDecision,
    HideSettleState,
};
use crate::ui::state::{UiState, WorkerCommand, WorkerHandle};
#[cfg(windows)]
use crate::ui::tray_win32_wake::{
    find_main_window_hwnd, force_window_frame_refresh, wake_main_window,
};

// Pencere görünürlüğü, WGL yeniden çizim patlaması ve bellek kırpma yöneticisi / Window visibility controller
pub(crate) struct WindowVisibility {
    main_hwnd: Arc<AtomicIsize>,
    window_hidden: Arc<AtomicBool>,
    hide_settle: HideSettleState,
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
            hide_settle: HideSettleState::new(),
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

    pub(crate) fn main_hwnd(&self) -> isize { self.main_hwnd.load(Ordering::Relaxed) }

    pub(crate) fn main_hwnd_ref(&self) -> Arc<AtomicIsize> { Arc::clone(&self.main_hwnd) }

    pub(crate) fn is_hidden(&self) -> bool { self.window_hidden.load(Ordering::Relaxed) }

    pub(crate) fn is_pending_hide(&self) -> bool { self.hide_settle.is_pending() }

    pub(crate) fn is_force_exit(&self) -> bool { self.force_exit }

    pub(crate) fn force_redraw_frames_remaining(&self) -> u8 { self.force_redraw_frames }

    // Ana HWND'yi yakalar ve ilk seferde Win11 açılır pencere stili ile konumunu uygular / Resolves HWND & styles
    pub(crate) fn ensure_main_hwnd(&mut self, state: &UiState, ctx: &egui::Context) {
        let mut hwnd = self.main_hwnd.load(Ordering::Relaxed);
        if hwnd == 0 {
            hwnd = resolve_main_hwnd(state);
            if hwnd != 0 {
                self.main_hwnd.store(hwnd, Ordering::Relaxed);
                if self.is_hidden() {
                    hide_viewport_and_settle(hwnd, ctx);
                }
            }
        }
        if self.flyout.ensure_styled(hwnd, state, ctx) && self.is_hidden() {
            hide_viewport_and_settle(hwnd, ctx);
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
        &mut self, ctx: &egui::Context, start_hidden: bool, icon_registered: bool,
    ) -> bool {
        let now = Instant::now();
        if start_hidden && icon_registered {
            self.window_hidden.store(true, Ordering::Relaxed);
            self.force_redraw_frames = 0;
            hide_viewport_and_settle(self.main_hwnd(), ctx);
            self.maybe_trim_on_hide(now);
            return true;
        }
        if start_hidden {
            // Tepsi simgesi kaydedilemediyse pencere görünür kalır / Never strand window without tray
            self.window_hidden.store(false, Ordering::Relaxed);
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        self.flyout.on_shown(now);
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
        if !self.is_pending_hide() && self.flyout.should_suppress_tray_reopen(now, from_tray_click) {
            return;
        }
        self.hide_settle.cancel();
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

    // Aşama 1: odağı devreder ve tek zamanlı uyanışla (outstanding=0) gizlemeyi kurar / Phase 1: yield focus & arm settle
    pub(crate) fn hide_window(&mut self, ctx: &egui::Context, worker: &WorkerHandle) {
        if self.is_hidden() || self.is_pending_hide() {
            return;
        }
        self.hide_settle.arm(Instant::now());
        self.force_redraw_frames = 0;
        worker.set_window_hidden(true);
        let _ = yield_focus_before_hide(self.main_hwnd());
        ctx.request_repaint_after(HideSettleState::initial_repaint_delay());
    }

    // Aşama 2: odak ve olaylar durulunca pencereyi gizler / Phase 2: hide once focus & events settle
    pub(crate) fn complete_pending_hide_at(
        &mut self, ctx: &egui::Context, worker: &WorkerHandle, now: Instant,
    ) -> bool {
        match self.hide_settle.evaluate(now, is_window_foreground(self.main_hwnd())) {
            HideSettleDecision::Idle => false,
            HideSettleDecision::Wait { repaint_after, retry_yield_focus } => {
                if retry_yield_focus {
                    let _ = yield_focus_before_hide(self.main_hwnd());
                }
                ctx.request_repaint_after(repaint_after);
                true
            }
            HideSettleDecision::ReadyToHide => {
                self.finish_hide_now(ctx, worker, now);
                true
            }
        }
    }

    fn finish_hide_now(&mut self, ctx: &egui::Context, worker: &WorkerHandle, now: Instant) {
        self.hide_settle.cancel();
        self.window_hidden.store(true, Ordering::Relaxed);
        self.force_redraw_frames = 0;
        self.flyout.on_hidden(now);
        worker.set_window_hidden(true);
        hide_viewport_and_settle(self.main_hwnd(), ctx);
        self.maybe_trim_on_hide(now);
    }

    // Odak kaybında açılır pencereyi otomatik gizler / Auto-hides flyout on focus loss
    pub(crate) fn handle_flyout_auto_hide(
        &mut self, ctx: &egui::Context, worker: &WorkerHandle,
        icon_registered: bool, screenshot_mode: bool,
    ) {
        if screenshot_mode || self.is_hidden() || self.is_pending_hide() || !icon_registered {
            return;
        }
        if self.flyout.poll_auto_hide(ctx) {
            self.hide_window(ctx, worker);
        }
    }

    pub(crate) fn rehide_after_background_wake(&self, ctx: &egui::Context) {
        hide_viewport_and_settle(self.main_hwnd(), ctx);
    }

    pub(crate) fn request_exit(&mut self, ctx: &egui::Context, worker: &WorkerHandle) {
        self.force_exit = true;
        self.hide_settle.cancel();
        self.window_hidden.store(false, Ordering::Relaxed);
        self.force_redraw_frames = 0;
        worker.set_window_hidden(false);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn maybe_trim_on_hide(&mut self, now: Instant) {
        if self.trim_scheduler.on_window_hidden(now, &self.memory_cfg) {
            let _ = trim_working_set();
        }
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

use std::sync::atomic::AtomicIsize;
use std::sync::Arc;
use std::time::Instant;

use egui::ViewportCommand;

use crate::ui::state::{UiState, WorkerHandle};
use crate::ui::tray::{
    build_tooltip_template, format_tray_tooltip, route_tray_event, TrayDispatch, TrayHandle,
    TrayLabels,
};
use crate::ui::tray_tooltip::TrayTooltipUpdater;
use crate::ui::tray_visibility::WindowVisibility;
use crate::ui::worker_handle::EndSessionHandback;
pub use crate::ui::{resolve_start_minimized, should_start_hidden};

// Sistem tepsisi olaylarını, ipucunu ve pencere görünürlüğünü koordine eder / Tray & visibility coordinator
pub struct TrayBridge {
    handle: Option<TrayHandle>,
    tooltip_updater: Option<TrayTooltipUpdater>,
    visibility: WindowVisibility,
}

impl TrayBridge {
    // Başlatma seçeneklerine göre tepsiyi ve ilk pencere görünürlüğünü kurar / Spawns tray for launch
    pub fn new_for_launch(
        state: &UiState,
        ctx: &egui::Context,
        enabled: bool,
        start_minimized: bool,
    ) -> Self {
        let mut bridge = Self::new(state, ctx, enabled);
        let _ = bridge
            .apply_initial_visibility(ctx, should_start_hidden(start_minimized, !enabled, true));
        bridge
    }

    // Etkinleştirildiyse (--screenshot dışı) sistem tepsisini başlatır / Spawns tray when enabled
    pub fn new(state: &UiState, ctx: &egui::Context, enabled: bool) -> Self {
        let visibility = WindowVisibility::new(state);
        let (main_hwnd, window_hidden) = visibility.shared_refs();
        let handle = if enabled {
            TrayHandle::spawn(
                &state.bundle.theme,
                TrayLabels::from_state(state),
                format_tray_tooltip(state),
                Some(ctx.clone()),
                main_hwnd,
                window_hidden,
            )
            .ok()
        } else {
            None
        };
        let tooltip_updater = handle
            .as_ref()
            .and_then(|h| h.build_tooltip_updater(build_tooltip_template(state)));
        Self { handle, tooltip_updater, visibility }
    }

    pub fn ensure_main_hwnd(&mut self, state: &UiState, ctx: &egui::Context) {
        self.visibility.ensure_main_hwnd(state, ctx);
    }

    pub fn sync_border_color(&self, state: &UiState) {
        self.visibility.sync_border_color(state);
    }

    pub fn reposition_flyout(&self, ctx: &egui::Context, logical_w: f32, logical_h: f32) {
        self.visibility.reposition_flyout(ctx, logical_w, logical_h);
    }

    pub fn request_exit(&mut self, ctx: &egui::Context, worker: &WorkerHandle) {
        self.visibility.request_exit(ctx, worker);
    }

    pub fn hide_to_tray(&mut self, ctx: &egui::Context, worker: &WorkerHandle) {
        if self.is_icon_registered() {
            self.visibility.hide_window(ctx, worker);
        }
    }

    // Odak kaybında açılır pencereyi tepsiye gizler / Auto-hides flyout when focus leaves
    pub fn handle_flyout_auto_hide(
        &mut self,
        ctx: &egui::Context,
        worker: &WorkerHandle,
        screenshot_mode: bool,
    ) {
        self.visibility.handle_flyout_auto_hide(
            ctx,
            worker,
            self.is_icon_registered(),
            screenshot_mode,
        );
    }

    pub fn main_hwnd(&self) -> isize {
        self.visibility.main_hwnd()
    }

    pub fn main_hwnd_ref(&self) -> Arc<AtomicIsize> {
        self.visibility.main_hwnd_ref()
    }

    pub fn is_hidden(&self) -> bool {
        self.visibility.is_hidden()
    }

    pub fn is_pending_hide(&self) -> bool {
        self.visibility.is_pending_hide()
    }

    // İki aşamalı gizlemenin ikinci adımını tamamlar / Completes phase-2 drain-then-hide
    pub fn complete_pending_hide(&mut self, ctx: &egui::Context, worker: &WorkerHandle) -> bool {
        self.visibility.complete_pending_hide_at(ctx, worker, Instant::now())
    }

    // Deterministik zaman damgasıyla ikinci aşamayı yürütür (test dostu) / Deterministic phase-2 completion
    pub fn complete_pending_hide_at(
        &mut self,
        ctx: &egui::Context,
        worker: &WorkerHandle,
        now: Instant,
    ) -> bool {
        self.visibility.complete_pending_hide_at(ctx, worker, now)
    }

    // Gizli veya gizlenmeyi beklerken ileri tarihli repaint planlanmamalıdır / Skips timer scheduling while hiding
    pub fn should_skip_repaint_schedule(&self) -> bool {
        self.is_hidden() || self.is_pending_hide()
    }

    // Kare başı tepsi/kapanış/gizleme yaşam döngüsünü işler; yalnızca pencere gizliyse erken döner / Per-frame tray lifecycle
    pub fn handle_frame_lifecycle(
        &mut self,
        ctx: &egui::Context,
        state: &mut UiState,
        worker: &WorkerHandle,
    ) -> bool {
        let hide_ready = self.is_pending_hide();
        self.process_events(ctx, state, worker);
        if hide_ready {
            let _ = self.complete_pending_hide(ctx, worker);
            if self.is_hidden() {
                return true;
            }
        }
        self.handle_close_request(ctx, state.bundle.user_settings.close_to_tray, worker);
        self.handle_flyout_auto_hide(ctx, worker, state.screenshot_mode);
        self.is_hidden()
    }

    pub fn is_icon_registered(&self) -> bool {
        self.handle.as_ref().is_some_and(TrayHandle::is_icon_registered)
    }

    // Açılışta yalnız tepsi kayıtlıysa gizli başlatır; aksi halde yeniden çizim patlamasını kurar / Applies initial visibility
    pub fn apply_initial_visibility(&mut self, ctx: &egui::Context, start_hidden: bool) -> bool {
        self.visibility
            .apply_initial_visibility(ctx, start_hidden, self.is_icon_registered())
    }

    pub fn force_redraw_frames_remaining(&self) -> u8 {
        self.visibility.force_redraw_frames_remaining()
    }

    pub fn consume_force_redraw_frame(&mut self) -> bool {
        self.visibility.consume_force_redraw_frame()
    }

    pub fn tooltip_updater(&self) -> Option<TrayTooltipUpdater> {
        self.tooltip_updater.clone()
    }

    // Tepsi WM_ENDSESSION işleyicisine doğrudan işçi kapanış kancasını bağlar / Connects worker shutdown hook
    pub fn set_shutdown_hook(&self, hook: EndSessionHandback) {
        if let Some(handle) = self.handle.as_ref() {
            handle.set_shutdown_hook(hook);
        }
    }

    // Açılış ısınma süresi dolduğunda tek seferlik soğuk sayfa kırpması yapar / One-shot startup trim
    pub fn maybe_trim_startup(&mut self) {
        self.visibility.maybe_trim_startup();
    }

    // Pencere kapatma isteğini close_to_tray ayarına göre yakalar / Intercepts window close to hide
    pub fn handle_close_request(
        &mut self,
        ctx: &egui::Context,
        close_to_tray: bool,
        worker: &WorkerHandle,
    ) {
        if !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        if self.is_icon_registered() && close_to_tray && !self.visibility.is_force_exit() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.visibility.hide_window(ctx, worker);
        }
    }

    // Tepsiden gelen tıklama ve menü olaylarını işler / Drains and applies tray events
    pub fn process_events(
        &mut self,
        ctx: &egui::Context,
        state: &mut UiState,
        worker: &WorkerHandle,
    ) {
        let mut events = Vec::new();
        if let Some(handle) = self.handle.as_ref() {
            while let Some(ev) = handle.try_recv() {
                events.push(ev);
            }
        }
        if events.is_empty() {
            return;
        }
        for ev in events {
            let dispatch = route_tray_event(state, ev);
            if let Some(ref cmd) = dispatch.worker_cmd {
                state.persist_applied_command(cmd);
            }
            self.apply_dispatch(ctx, worker, &dispatch);
        }
        if self.is_hidden() && !self.visibility.is_force_exit() {
            // Arka plan komutu için geçici uyandırılan pencere gizli kalmalı / Keep window hidden
            self.visibility.rehide_after_background_wake(ctx);
        }
    }

    // Yönlendirilmiş tepsi sonucunu pencere ve arka plan işçisine uygular / Applies routed tray dispatch
    pub fn apply_dispatch(
        &mut self,
        ctx: &egui::Context,
        worker: &WorkerHandle,
        dispatch: &TrayDispatch,
    ) {
        if let Some(cmd) = dispatch.worker_cmd.clone() {
            worker.send(cmd);
        }
        if dispatch.reveal_window {
            self.visibility
                .show_window(ctx, worker, dispatch.from_tray_click);
        } else if dispatch.hide_window {
            self.visibility.hide_window(ctx, worker);
        }
        if dispatch.request_exit {
            self.visibility.request_exit(ctx, worker);
        }
    }

    // Tepsi ipucu, şablon ve dil etiketlerini canlı durumla eşitler / Syncs live tooltip and i18n labels
    pub fn sync(&mut self, state: &UiState) {
        if let Some(handle) = self.handle.as_mut() {
            handle.update_tooltip(format_tray_tooltip(state));
            handle.update_labels(TrayLabels::from_state(state));
        }
        if let Some(updater) = self.tooltip_updater.as_ref() {
            updater.update_template(build_tooltip_template(state));
        }
    }
}

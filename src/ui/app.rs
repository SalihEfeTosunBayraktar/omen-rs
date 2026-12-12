use std::time::Duration;

use egui::{CentralPanel, Frame, Key, Margin, ScrollArea};

use crate::config::ConfigBundle;
use crate::service::AutostartService;
use crate::ui::app_actions::dispatch_ui_actions;
use crate::ui::autostart_state::init_autostart_service;
use crate::ui::dashboard_view::render_dashboard;
use crate::ui::header::render_header;
use crate::ui::screenshot::{ScreenshotCapture, CAPTURE_REPAINT_MS};
use crate::ui::settings_view::render_settings;
use crate::ui::sidebar::render_navigation;
use crate::ui::state::{NavTab, UiAction, UiState, WorkerHandle};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::thermal_view::render_thermal;
use crate::ui::tray_bridge::TrayBridge;
use crate::ui::tray_tooltip::WorkerHiddenState;
use crate::ui::window_chrome::{handle_window_resize, paint_window_border};
use crate::ui::worker_startup::StartupApplyConfig;
use crate::ui::LaunchOptions;

// Ana eframe masaüstü uygulama kabuğu / Main eframe desktop application shell
pub struct OmenApp {
    state: UiState,
    theme: ThemeBridge,
    worker: WorkerHandle,
    tray: TrayBridge,
    autostart: Option<AutostartService>,
    capture: Option<ScreenshotCapture>,
}

impl OmenApp {
    pub fn new(bundle: ConfigBundle, ctx: &egui::Context, launch: LaunchOptions) -> Self {
        let theme = ThemeBridge::new(&bundle.theme, &bundle.user_settings.theme);
        theme.apply_to_ctx(ctx);
        let mut state = UiState::new(bundle);
        state.screenshot_mode = launch.screenshot_path.is_some();
        if let Some(tab) = launch.initial_tab {
            state.set_tab(tab);
        }
        state.theme_dirty = false;
        let autostart = init_autostart_service(&mut state);
        let tray = TrayBridge::new_for_launch(
            &state,
            ctx,
            launch.screenshot_path.is_none(),
            launch.start_minimized,
        );
        let hidden = WorkerHiddenState::new(tray.hidden_flag(), tray.tooltip_updater());
        let mut startup_apply = StartupApplyConfig::from_user_settings(&state.bundle.user_settings);
        if launch.screenshot_path.is_some() {
            startup_apply.enabled = false;
        }
        let worker = WorkerHandle::spawn(
            state.bundle.app.clone(),
            state.is_safe_mode(),
            state.bundle.user_settings.refresh_ms,
            Some(ctx.clone()),
            hidden,
            startup_apply,
        );
        tray.set_shutdown_hook(worker.end_session_handback());
        worker.set_window_hidden(tray.is_hidden());
        Self {
            state,
            theme,
            worker,
            tray,
            autostart,
            capture: launch.screenshot_path.map(ScreenshotCapture::new),
        }
    }

    fn drain_worker_events(&mut self) {
        while let Some(event) = self.worker.try_recv() {
            self.state.ingest_event(event);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|input| {
            if input.key_pressed(Key::Num1) {
                actions.push(UiAction::SelectTab(NavTab::Dashboard));
            } else if input.key_pressed(Key::Num2) {
                actions.push(UiAction::SelectTab(NavTab::Thermal));
            } else if input.key_pressed(Key::Num3) {
                actions.push(UiAction::SelectTab(NavTab::Settings));
            } else if input.key_pressed(Key::T) {
                actions.push(UiAction::ToggleTheme);
            } else if input.key_pressed(Key::R) {
                actions.push(UiAction::RefreshNow);
            }
        });
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        if self.state.theme_dirty {
            self.theme = ThemeBridge::new(
                &self.state.bundle.theme,
                &self.state.bundle.user_settings.theme,
            );
            self.theme.apply_to_ctx(ctx);
            self.state.theme_dirty = false;
        }
    }

    fn render_shell(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        handle_window_resize(ctx, &self.theme);
        render_header(ctx, &self.state, &self.theme, actions);
        render_navigation(ctx, &self.state, &self.theme, actions);
        let pad = self.theme.config.spacing.lg as i8;
        CentralPanel::default()
            .frame(Frame::new().fill(self.theme.palette.background).inner_margin(Margin::same(pad)))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| match self.state.active_tab {
                    NavTab::Dashboard => render_dashboard(ui, &self.state, &self.theme),
                    NavTab::Thermal => render_thermal(ui, &mut self.state, &self.theme, actions),
                    NavTab::Settings => render_settings(ui, &mut self.state, &self.theme, actions),
                });
            });
        paint_window_border(ctx, &self.theme);
    }

    // Geri yükleme patlamasında gecikmesiz, normal akışta yenileme aralığında yeniden boyar / Schedules next repaint
    fn schedule_next_repaint(&mut self, ctx: &egui::Context) {
        let burst = self.tray.consume_force_redraw_frame();
        if let Some(cap) = self.capture.as_mut() {
            cap.maybe_request(ctx, self.state.snapshot.is_some());
            if burst {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(CAPTURE_REPAINT_MS));
            }
        } else if burst {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(
                self.state.bundle.user_settings.refresh_ms,
            ));
        }
    }
}

impl eframe::App for OmenApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tray.ensure_main_hwnd(&self.state);
        self.drain_worker_events();
        self.tray.process_events(ctx, &mut self.state, &self.worker);
        self.tray.handle_close_request(
            ctx,
            self.state.bundle.user_settings.close_to_tray,
            &self.worker,
        );
        if self.tray.is_hidden() {
            // Tepsiye gizliyken GPU çizimi ve yeniden boyama tamamen durur / Zero GPU repaints when hidden
            return;
        }
        if self.capture.as_mut().is_some_and(|c| c.process_events(ctx)) {
            return;
        }
        self.tray.maybe_trim_startup();
        let mut actions = Vec::new();
        self.handle_shortcuts(ctx, &mut actions);
        self.render_shell(ctx, &mut actions);
        dispatch_ui_actions(&mut self.state, &self.worker, self.autostart.as_ref(), actions);
        self.sync_theme(ctx);
        self.tray.sync(&self.state);
        self.schedule_next_repaint(ctx);
    }
}

use std::time::Duration;

use egui::{CentralPanel, Frame, Key, Margin, ScrollArea, ViewportCommand};

use crate::config::ConfigBundle;
use crate::model::hardware::FanMode;
use crate::service::AutostartService;
use crate::ui::app_actions::dispatch_ui_actions;
use crate::ui::autostart_state::init_autostart_service;
use crate::ui::flyout_footer::{render_flyout_main_footer, render_flyout_settings_footer};
use crate::ui::flyout_geometry::target_flyout_size;
use crate::ui::flyout_header::render_flyout_header;
use crate::ui::flyout_main::render_flyout_main;
use crate::ui::flyout_settings::render_flyout_settings;
use crate::ui::flyout_shell::paint_flyout_border;
use crate::ui::screenshot::{ScreenshotCapture, CAPTURE_REPAINT_MS};
use crate::ui::state::{NavTab, UiAction, UiState, WorkerHandle};
use crate::ui::theme_bridge::ThemeBridge;
use crate::ui::tray_bridge::TrayBridge;
use crate::ui::tray_tooltip::WorkerHiddenState;
use crate::ui::worker_startup::StartupApplyConfig;
use crate::ui::LaunchOptions;

const PANEL_PAD_Y: i8 = 10;

// Ana eframe tepsi açılır penceresi uygulama kabuğu / Main eframe tray flyout application shell
pub struct OmenApp {
    state: UiState,
    theme: ThemeBridge,
    worker: WorkerHandle,
    tray: TrayBridge,
    autostart: Option<AutostartService>,
    capture: Option<ScreenshotCapture>,
    last_flyout_size: (f32, f32),
}

impl OmenApp {
    pub fn new(bundle: ConfigBundle, ctx: &egui::Context, launch: LaunchOptions) -> Self {
        let theme = ThemeBridge::new(&bundle.theme, &bundle.user_settings.theme);
        theme.apply_to_ctx(ctx);
        let mut state = build_initial_state(bundle, &launch);
        let autostart = init_autostart_service(&mut state);
        let tray = TrayBridge::new_for_launch(&state, ctx, launch.screenshot_path.is_none(), launch.start_minimized);
        let worker = spawn_worker_for_launch(&state, &tray, ctx, launch.screenshot_path.is_some());
        let last_flyout_size = target_flyout_size(
            state.active_tab,
            state.active_fan_mode,
            state.bundle.user_settings.curve_chart_expanded,
            false,
            &theme.config.layout,
        );
        Self { state, theme, worker, tray, autostart, capture: launch.screenshot_path.map(ScreenshotCapture::new), last_flyout_size }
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
        let mut escape_pressed = false;
        ctx.input(|input| {
            if input.key_pressed(Key::Escape) {
                escape_pressed = true;
            } else if input.key_pressed(Key::Num1) {
                actions.push(UiAction::SelectTab(NavTab::Main));
            } else if input.key_pressed(Key::Num2) {
                actions.push(UiAction::SelectTab(NavTab::Settings));
            } else if input.key_pressed(Key::T) {
                actions.push(UiAction::ToggleTheme);
            } else if input.key_pressed(Key::R) {
                actions.push(UiAction::RefreshNow);
            }
        });
        if escape_pressed && !self.state.screenshot_mode {
            if self.state.profile_ui.is_editing() {
                self.state.profile_ui.cancel_editing();
            } else if self.state.active_tab == NavTab::Settings {
                actions.push(UiAction::SelectTab(NavTab::Main));
            } else {
                self.tray.hide_to_tray(ctx, &self.worker);
            }
        }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        if self.state.theme_dirty {
            self.theme = ThemeBridge::new(
                &self.state.bundle.theme,
                &self.state.bundle.user_settings.theme,
            );
            self.theme.apply_to_ctx(ctx);
            self.tray.sync_border_color(&self.state);
            self.state.theme_dirty = false;
        }
    }

    // Aktif görünüm veya moda göre açılır pencereyi dinamik boyutlandırır ve sağ alta sabitler / Dynamic resize
    fn sync_flyout_size(&mut self, ctx: &egui::Context) {
        let target = target_flyout_size(
            self.state.active_tab,
            self.state.active_fan_mode,
            self.state.bundle.user_settings.curve_chart_expanded,
            self.state.has_main_banner(),
            &self.theme.config.layout,
        );
        if (target.0 - self.last_flyout_size.0).abs() > f32::EPSILON
            || (target.1 - self.last_flyout_size.1).abs() > f32::EPSILON
        {
            self.last_flyout_size = target;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(target.0, target.1)));
            self.tray.reposition_flyout(ctx, target.0, target.1);
            ctx.request_repaint();
        }
    }

    fn render_shell(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        let writable = self.state.elevated && !self.state.is_safe_mode();
        render_flyout_header(ctx, &self.state, &self.theme, actions);
        match self.state.active_tab {
            NavTab::Main => render_flyout_main_footer(ctx, &self.state, &self.theme, writable, actions),
            NavTab::Settings => render_flyout_settings_footer(ctx, &self.state, &self.theme, actions),
        }
        let pad_x = self.theme.config.spacing.md as i8;
        let frame = Frame::new()
            .fill(self.theme.palette.background)
            .inner_margin(Margin::symmetric(pad_x, PANEL_PAD_Y));
        CentralPanel::default().frame(frame).show(ctx, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                match self.state.active_tab {
                    NavTab::Main => render_flyout_main(ui, &mut self.state, &self.theme, writable, actions),
                    NavTab::Settings => render_flyout_settings(ui, &mut self.state, &self.theme, actions),
                }
            });
        });
        paint_flyout_border(ctx, &self.theme);
    }

    // Geri yükleme patlamasında gecikmesiz, normal akışta yenileme aralığında yeniden boyar / Schedules next repaint
    fn schedule_next_repaint(&mut self, ctx: &egui::Context) {
        let burst = self.tray.consume_force_redraw_frame();
        if let Some(cap) = self.capture.as_mut() {
            cap.maybe_request(ctx, self.state.snapshot.is_some());
        }
        if burst {
            ctx.request_repaint();
            return;
        }
        let delay_ms = if self.capture.is_some() {
            CAPTURE_REPAINT_MS
        } else {
            self.state.bundle.user_settings.refresh_ms
        };
        ctx.request_repaint_after(Duration::from_millis(delay_ms));
    }
}

fn spawn_worker_for_launch(
    state: &UiState,
    tray: &TrayBridge,
    ctx: &egui::Context,
    screenshot_mode: bool,
) -> WorkerHandle {
    let hidden = WorkerHiddenState::new(tray.hidden_flag(), tray.tooltip_updater());
    let mut startup_apply = StartupApplyConfig::from_user_settings(&state.bundle.user_settings);
    if screenshot_mode {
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
    worker
}

fn build_initial_state(bundle: ConfigBundle, launch: &LaunchOptions) -> UiState {
    let mut state = UiState::new(bundle);
    state.screenshot_mode = launch.screenshot_path.is_some();
    if let Some(tab) = launch.initial_tab {
        state.set_tab(tab);
    }
    if state.screenshot_mode {
        if let Some(preview) = launch.screenshot_preview {
            let mode = preview.to_fan_mode();
            state.active_fan_mode = mode;
            state.screenshot_preview_override = Some(mode);
            if let FanMode::Manual { cpu_level, gpu_level } = mode {
                state.manual_cpu_level = cpu_level;
                state.manual_gpu_level = gpu_level;
            }
            if matches!(mode, FanMode::Curve { .. }) {
                state.bundle.user_settings.curve_chart_expanded = true;
                state.draft_settings.curve_chart_expanded = true;
            }
        }
    }
    state.theme_dirty = false;
    state
}

impl eframe::App for OmenApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tray.ensure_main_hwnd(&self.state, ctx);
        self.drain_worker_events();
        self.tray.process_events(ctx, &mut self.state, &self.worker);
        self.tray.handle_close_request(ctx, self.state.bundle.user_settings.close_to_tray, &self.worker);
        self.tray.handle_flyout_auto_hide(ctx, &self.worker, self.state.screenshot_mode);
        if self.tray.is_hidden() || self.capture.as_mut().is_some_and(|c| c.process_events(ctx)) {
            return;
        }
        self.tray.maybe_trim_startup();
        self.sync_flyout_size(ctx);
        let mut actions = Vec::new();
        self.handle_shortcuts(ctx, &mut actions);
        self.render_shell(ctx, &mut actions);
        if dispatch_ui_actions(&mut self.state, &self.worker, self.autostart.as_ref(), actions) {
            self.tray.request_exit(ctx, &self.worker);
            return;
        }
        self.sync_theme(ctx);
        self.sync_flyout_size(ctx);
        self.tray.sync(&self.state);
        self.schedule_next_repaint(ctx);
    }
}

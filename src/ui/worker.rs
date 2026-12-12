use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::config::AppConfig;
use crate::hardware::{BiosTransport, CoexistenceDetector, ProcessTerminator, TelemetryProvider};
use crate::model::error::ServiceError;
use crate::model::hardware::ThermalProfile;
use crate::model::telemetry::{MonitorSnapshot, PowerSource};
use crate::service::MonitorService;
use crate::ui::tray_tooltip::WorkerHiddenState;
use crate::ui::worker_coexistence::dispatch_coexistence_command;
use crate::ui::worker_curve::WorkerCurveState;
use crate::ui::worker_guard::{run_tick_pipeline, StartupGuardInput};
pub use crate::ui::worker_handle::{
    EndSessionHandback, ShutdownSignal, WorkerHandle, END_SESSION_WAIT_MS,
};
pub use crate::ui::worker_protocol::{
    apply_safe_mode_toggle, build_worker_snapshot, feedback_from_service_error, is_fan_mode_command,
    is_feedback_resolved, measure_self_ram_mb, run_write_command, ActionFeedback, FeedbackOrigin,
    WorkerCommand, WorkerEvent, WorkerSnapshot,
};
pub use crate::ui::worker_startup::{
    apply_startup_settings, run_shutdown_handback, StartupApplyConfig, StartupTickContext,
    WorkerStartupState,
};

// Test edilebilir arka plan iş parçacığı yürütücüsü / Generic background worker runner
pub struct WorkerRunner<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector> {
    service: MonitorService<B, T, C>,
    config: AppConfig,
    elevated: bool,
    refresh_ms: u64,
    on_battery: bool,
    last_selected_profile: Option<ThermalProfile>,
    last_temp_pair: (Option<f32>, Option<f32>),
    curve_state: WorkerCurveState,
    startup: WorkerStartupState,
    evt_tx: Sender<WorkerEvent>,
    repaint_ctx: Option<egui::Context>,
    hidden: WorkerHiddenState,
    shutdown_signal: Option<ShutdownSignal>,
    terminator: Option<Box<dyn ProcessTerminator>>,
}

impl<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector> WorkerRunner<B, T, C> {
    // Enjekte edilmiş servis ile yürütücü kurar / Builds runner with injected MonitorService
    pub fn new_with_service(
        service: MonitorService<B, T, C>, config: AppConfig, refresh_ms: u64,
        evt_tx: Sender<WorkerEvent>, repaint_ctx: Option<egui::Context>,
    ) -> Self {
        let elevated = service.controller().bios().is_elevated();
        let startup = WorkerStartupState::disabled(config.fan_curve.default_curve());
        Self {
            service, config, elevated, refresh_ms, on_battery: false,
            last_selected_profile: None, last_temp_pair: (None, None),
            curve_state: WorkerCurveState::new(), startup, evt_tx, repaint_ctx,
            hidden: WorkerHiddenState::visible_default(),
            shutdown_signal: None,
            terminator: None,
        }
    }

    // Açılışta otomatik uygulanacak kayıtlı ayarları enjekte eder / Injects startup auto-apply config
    pub fn with_startup_apply(mut self, startup_apply: StartupApplyConfig) -> Self {
        self.startup.set_config(startup_apply);
        self
    }

    // Pencere gizlilik ve tepsi ipucu durumunu bağlar / Attaches window-hidden and tray-tip state
    pub fn with_hidden_state(mut self, hidden: WorkerHiddenState) -> Self {
        self.hidden = hidden;
        self
    }

    // Oturum kapanışı tamamlama sinyalini bağlar / Attaches shutdown handback completion signal
    pub fn with_shutdown_signal(mut self, signal: ShutdownSignal) -> Self {
        self.shutdown_signal = Some(signal);
        self
    }

    // Süreç sonlandırıcı bağımlılığını enjekte eder / Injects ProcessTerminator dependency
    pub fn with_terminator(mut self, terminator: Box<dyn ProcessTerminator>) -> Self {
        self.terminator = Some(terminator);
        self
    }

    pub fn service(&self) -> &MonitorService<B, T, C> {
        &self.service
    }

    pub fn run(&mut self, cmd_rx: Receiver<WorkerCommand>) {
        self.emit_snapshot_at(Instant::now());
        loop {
            let wait = Duration::from_millis(self.refresh_ms.max(self.config.polling.min_refresh_ms));
            match cmd_rx.recv_timeout(wait) {
                Ok(WorkerCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                    self.shutdown_handback();
                    break;
                }
                Ok(cmd) => self.handle_command_at(cmd, Instant::now()),
                Err(RecvTimeoutError::Timeout) => self.tick_at(Instant::now()),
            }
        }
    }

    // Periyodik adım: önce termal koruma, sonra açılış uygulaması, eğri ve EC watchdog / Periodic tick
    pub fn tick_at(&mut self, now: Instant) {
        self.run_cycle(now, true);
    }

    // Gelen tek bir komutu belirtilen zaman damgasında işler / Processes a single command deterministically
    pub fn handle_command_at(&mut self, cmd: WorkerCommand, now: Instant) {
        match cmd {
            WorkerCommand::RefreshNow => {
                self.service.invalidate_poll_caches();
                self.emit_snapshot_at(now);
            }
            WorkerCommand::SetRefreshInterval(ms) => {
                let p = &self.config.polling;
                self.refresh_ms = ms.clamp(p.min_refresh_ms, p.max_refresh_ms);
            }
            WorkerCommand::SetSafeMode(on) => self.handle_safe_mode(on, now),
            WorkerCommand::Shutdown => self.shutdown_handback(),
            other => self.route_command(other, now),
        }
    }

    // Kapanışta manuel/eğri/maksimum fan açıksa BIOS Otomatik devrini uygular / Restores Auto on exit
    pub fn shutdown_handback(&mut self) {
        run_shutdown_handback(
            &mut self.service, self.elevated, self.last_selected_profile, self.on_battery,
        );
        if let Some(signal) = self.shutdown_signal.as_ref() {
            signal.mark_completed();
        }
    }

    fn handle_safe_mode(&mut self, enabled: bool, now: Instant) {
        if let Some(fb) = apply_safe_mode_toggle(&mut self.service, enabled, self.elevated, now) {
            let _ = self.evt_tx.send(WorkerEvent::CommandResult(fb));
        }
        self.emit_snapshot_at(now);
    }

    fn route_command(&mut self, cmd: WorkerCommand, now: Instant) {
        if matches!(cmd, WorkerCommand::ApplyFanCurve { .. }) && self.last_temp_pair == (None, None) {
            let snap = self.service.sample(now);
            self.update_cached_telemetry(&snap);
        }
        if let Some(res) = self.curve_state.dispatch_command(
            &mut self.service, &self.config, &cmd, self.last_temp_pair, self.elevated, now,
        ) {
            match res {
                Ok(Some(key)) => self.emit_ok_and_refresh(key, now),
                Ok(None) => {}
                Err(err) => self.emit_error(&err),
            }
            return;
        }
        if let Some(fb) = dispatch_coexistence_command(
            &mut self.service, self.terminator.as_deref(), &cmd, self.elevated,
        ) {
            let _ = self.evt_tx.send(WorkerEvent::CommandResult(fb));
            self.service.invalidate_coexistence_cache();
            self.emit_snapshot_at(now);
            return;
        }
        self.dispatch_write(cmd, now);
    }

    fn dispatch_write(&mut self, cmd: WorkerCommand, now: Instant) {
        let is_fan_mode = is_fan_mode_command(&cmd);
        let selected_profile = match cmd {
            WorkerCommand::SetThermalProfile(p) => Some(p),
            _ => None,
        };
        let Some(result) = run_write_command(&mut self.service, cmd, self.on_battery) else { return };
        match result {
            Ok(key) => {
                if let Some(profile) = selected_profile { self.last_selected_profile = Some(profile); }
                if is_fan_mode {
                    self.curve_state.reset_evaluator();
                    let mode = self.service.controller().active_mode();
                    self.service.watchdog_mut().notify_mode_changed(mode, now);
                }
                self.emit_ok_and_refresh(key, now);
            }
            Err(err) => self.emit_error(&err),
        }
    }

    fn emit_ok_and_refresh(&mut self, key: &str, now: Instant) {
        let _ = self.evt_tx.send(WorkerEvent::CommandResult(ActionFeedback::ok(key, None, FeedbackOrigin::General)));
        self.service.invalidate_poll_caches();
        self.emit_snapshot_at(now);
    }

    fn emit_error(&self, err: &ServiceError) {
        let _ = self.evt_tx.send(WorkerEvent::CommandResult(feedback_from_service_error(err)));
        self.request_repaint();
    }

    fn update_cached_telemetry(&mut self, monitor: &MonitorSnapshot) {
        self.on_battery = monitor.telemetry.power.source == PowerSource::Battery;
        let gpu = monitor.telemetry.gpu.as_ref().and_then(|g| g.temp_celsius.map(|v| v as f32));
        self.last_temp_pair = (monitor.telemetry.cpu.temp_celsius, gpu);
    }

    fn emit_snapshot_at(&mut self, now: Instant) {
        self.run_cycle(now, false);
    }

    fn run_cycle(&mut self, now: Instant, periodic: bool) {
        let mut monitor = self.service.sample(now);
        self.update_cached_telemetry(&monitor);
        if periodic || self.startup.is_pending(&monitor, self.elevated) {
            let input = StartupGuardInput {
                config: &self.config, temps: self.last_temp_pair,
                on_battery: self.on_battery, elevated: self.elevated, now,
            };
            for fb in run_tick_pipeline(
                &mut self.service, &mut self.curve_state, &mut self.startup,
                &mut monitor, &mut self.last_selected_profile, input, periodic,
            ) {
                let _ = self.evt_tx.send(WorkerEvent::CommandResult(fb));
            }
        }
        self.send_snapshot(monitor, now);
    }

    fn send_snapshot(&mut self, monitor: MonitorSnapshot, now: Instant) {
        let active_fan_mode = self.service.controller().active_mode();
        if self.hidden.is_hidden() {
            self.hidden.on_hidden_snapshot(&monitor, active_fan_mode, &self.config.memory, now);
            return;
        }
        let payload = build_worker_snapshot(&self.service, monitor, self.config.coexistence.bytes_per_mb, self.elevated);
        let _ = self.evt_tx.send(WorkerEvent::Snapshot(Box::new(payload)));
        self.request_repaint();
    }

    fn request_repaint(&self) {
        if !self.hidden.is_hidden() {
            if let Some(ctx) = self.repaint_ctx.as_ref() { ctx.request_repaint(); }
        }
    }
}

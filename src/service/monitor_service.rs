use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::AppConfig;
use crate::hardware::bios_trait::{BiosTransport, CoexistenceDetector, TelemetryProvider};
use crate::model::error::{HardwareError, ServiceError};
use crate::model::hardware::HardwareSnapshot;
use crate::model::telemetry::{CoexistenceStats, MonitorSnapshot, TelemetrySample};
use crate::model::watchdog::{GuardDecision, WatchdogTickOutcome};
use crate::service::fan_controller::FanController;
use crate::service::ring_buffer::RingBuffer;
use crate::service::thermal_guard::ThermalGuard;
use crate::service::watchdog::EcWatchdog;

// Telemetri, WMI anlık görüntüsü ve OGH çakışmasını aralıklı önbellekle birleştirir / Cadenced monitor service
pub struct MonitorService<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector> {
    controller: FanController<B>,
    watchdog: EcWatchdog,
    thermal_guard: ThermalGuard,
    telemetry: T,
    coexistence: C,
    history: RingBuffer<TelemetrySample>,
    hardware_interval: Duration,
    coexistence_interval: Duration,
    last_hardware_poll: Option<Instant>,
    last_coexistence_poll: Option<Instant>,
    cached_hardware: Option<HardwareSnapshot>,
    cached_hardware_error: Option<String>,
    cached_coexistence: Option<CoexistenceStats>,
}

impl<B: BiosTransport, T: TelemetryProvider, C: CoexistenceDetector> MonitorService<B, T, C> {
    pub fn new(
        bios: B,
        telemetry: T,
        coexistence: C,
        config: AppConfig,
        safe_mode: bool,
    ) -> Self {
        let history = RingBuffer::new(config.polling.history_capacity);
        let watchdog = EcWatchdog::new(&config.watchdog);
        let thermal_guard = ThermalGuard::new(config.thermal_guard.clone());
        let hardware_interval = Duration::from_millis(config.polling.hardware_interval_ms);
        let coexistence_interval = Duration::from_millis(config.polling.coexistence_interval_ms);
        let controller = FanController::new(bios, config, safe_mode);
        Self {
            controller,
            watchdog,
            thermal_guard,
            telemetry,
            coexistence,
            history,
            hardware_interval,
            coexistence_interval,
            last_hardware_poll: None,
            last_coexistence_poll: None,
            cached_hardware: None,
            cached_hardware_error: None,
            cached_coexistence: None,
        }
    }

    pub fn controller(&self) -> &FanController<B> {
        &self.controller
    }

    pub fn controller_mut(&mut self) -> &mut FanController<B> {
        &mut self.controller
    }

    pub fn watchdog(&self) -> &EcWatchdog {
        &self.watchdog
    }

    pub fn watchdog_mut(&mut self) -> &mut EcWatchdog {
        &mut self.watchdog
    }

    pub fn thermal_guard(&self) -> &ThermalGuard {
        &self.thermal_guard
    }

    pub fn thermal_guard_mut(&mut self) -> &mut ThermalGuard {
        &mut self.thermal_guard
    }

    // Güncel anlık görüntüye göre acil termal koruma kararını değerlendirir / Evaluates thermal guard step
    pub fn evaluate_thermal_guard(&mut self, snapshot: &MonitorSnapshot) -> GuardDecision {
        let cpu_temp = snapshot.telemetry.cpu.temp_celsius;
        let gpu_temp = snapshot
            .telemetry
            .gpu
            .as_ref()
            .and_then(|g| g.temp_celsius.map(|v| v as f32));
        let fan1_rpm = snapshot.hardware.as_ref().and_then(|h| h.cpu_fan_rpm);
        let fan2_rpm = snapshot.hardware.as_ref().and_then(|h| h.gpu_fan_rpm);
        let active_mode = self.controller.active_mode();
        self.thermal_guard
            .evaluate(cpu_temp, gpu_temp, fan1_rpm, fan2_rpm, active_mode)
    }

    pub fn history(&self) -> &RingBuffer<TelemetrySample> {
        &self.history
    }

    // Bir sonraki örnekte WMI ve OGH taramalarını hemen yeniler / Forces fresh polls on next sample
    pub fn invalidate_poll_caches(&mut self) {
        self.last_hardware_poll = None;
        self.last_coexistence_poll = None;
    }

    // Yalnız OGH çakışma önbelleğini temizler / Invalidates coexistence scan cache immediately
    pub fn invalidate_coexistence_cache(&mut self) {
        self.last_coexistence_poll = None;
    }

    // Önbelleği atlayarak taze OGH süreç taraması yapar / Runs immediate fresh coexistence scan
    pub fn scan_coexistence_fresh(&mut self) -> CoexistenceStats {
        let fresh = self.coexistence.scan_coexistence();
        self.cached_coexistence = Some(fresh.clone());
        self.last_coexistence_poll = None;
        fresh
    }

    // Tüm önbellekleri temizleyip anında taze anlık görüntü toplar / Forces fresh snapshot poll
    pub fn poll_fresh(&mut self, now: Instant) -> MonitorSnapshot {
        self.invalidate_poll_caches();
        self.sample(now)
    }

    // Zaman aşımı koruyucu döngüsünü işletir / Advances EC keep-alive watchdog safely
    pub fn tick_watchdog(&mut self, now: Instant) -> Result<WatchdogTickOutcome, ServiceError> {
        self.watchdog.tick(&self.controller, now)
    }

    // Uyku veya güvenli mod sonrası EC canlı tutmayı hemen yeniler / Immediate watchdog resync
    pub fn force_resync_watchdog(
        &mut self,
        now: Instant,
    ) -> Result<WatchdogTickOutcome, ServiceError> {
        self.watchdog.force_resync(&self.controller, now)
    }

    // Tüm kaynaklardan tek bir anlık görüntü toplar ve geçmişe ekler / Collects combined snapshot
    pub fn sample(&mut self, now: Instant) -> MonitorSnapshot {
        let timestamp_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.sample_with_timestamp(now, timestamp_secs)
    }

    // Test edilebilir zaman damgasıyla aralıklı önbellekli anlık görüntü toplar / Cadenced snapshot
    pub fn sample_with_timestamp(&mut self, now: Instant, timestamp_secs: u64) -> MonitorSnapshot {
        let telemetry = self.telemetry.collect_telemetry();
        let coexistence = self.poll_coexistence_if_due(now);
        let (hardware, hardware_error) = self.poll_hardware_if_due(now);
        let sample = TelemetrySample {
            timestamp_secs,
            cpu_usage_percent: telemetry.cpu.usage_percent,
            cpu_temp_celsius: telemetry.cpu.temp_celsius,
            gpu_temp_celsius: telemetry
                .gpu
                .as_ref()
                .and_then(|g| g.temp_celsius.map(|v| v as f32)),
            gpu_util_percent: telemetry
                .gpu
                .as_ref()
                .and_then(|g| g.utilization_percent.map(|v| v as f32)),
            cpu_fan_rpm: hardware.as_ref().and_then(|h| h.cpu_fan_rpm),
            gpu_fan_rpm: hardware.as_ref().and_then(|h| h.gpu_fan_rpm),
        };
        self.history.push(sample);
        let watchdog_state = self.watchdog.status(self.controller.active_mode(), now);
        let thermal_guard_status = self.thermal_guard.status();
        MonitorSnapshot {
            telemetry,
            hardware,
            hardware_error,
            coexistence,
            watchdog_state,
            thermal_guard_status,
        }
    }

    fn poll_coexistence_if_due(&mut self, now: Instant) -> CoexistenceStats {
        let due = self
            .last_coexistence_poll
            .is_none_or(|prev| now.saturating_duration_since(prev) >= self.coexistence_interval);
        if due {
            let fresh = self.coexistence.scan_coexistence();
            self.cached_coexistence = Some(fresh.clone());
            self.last_coexistence_poll = Some(now);
            return fresh;
        }
        self.cached_coexistence.clone().unwrap_or(CoexistenceStats {
            processes: Vec::new(),
            total_ram_mb: 0.0,
            conflict_detected: false,
        })
    }

    fn poll_hardware_if_due(&mut self, now: Instant) -> (Option<HardwareSnapshot>, Option<String>) {
        // Yönetici yetkisi yoksa WMI çağrısı kısa devre edilir / Short-circuits WMI when not elevated
        if !self.controller.bios().is_elevated() {
            if self.cached_hardware_error.is_none() {
                self.cached_hardware = None;
                self.cached_hardware_error = Some(
                    HardwareError::AccessDenied("administrator privileges required".into())
                        .to_string(),
                );
                self.last_hardware_poll = Some(now);
            }
            return (None, self.cached_hardware_error.clone());
        }
        let due = self
            .last_hardware_poll
            .is_none_or(|prev| now.saturating_duration_since(prev) >= self.hardware_interval);
        if due {
            match self.controller.discover_hardware() {
                Ok(snap) => {
                    self.cached_hardware = Some(snap);
                    self.cached_hardware_error = None;
                }
                Err(err) => {
                    self.cached_hardware = None;
                    self.cached_hardware_error = Some(err.to_string());
                }
            }
            self.last_hardware_poll = Some(now);
        }
        (
            self.cached_hardware.clone(),
            self.cached_hardware_error.clone(),
        )
    }
}

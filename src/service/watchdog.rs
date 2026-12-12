use std::time::{Duration, Instant};

use crate::config::app_config::WatchdogConfig;
use crate::hardware::bios_trait::BiosTransport;
use crate::model::error::ServiceError;
use crate::model::hardware::FanMode;
use crate::model::watchdog::{WatchdogState, WatchdogTickOutcome};
use crate::service::fan_controller::FanController;

// 120s EC zaman aşımını önleyen canlı tutma denetleyicisi / EC 120s timeout keep-alive controller
pub struct EcWatchdog {
    interval: Duration,
    last_pulse: Option<Instant>,
    paused: bool,
}

impl EcWatchdog {
    pub fn new(config: &WatchdogConfig) -> Self {
        Self {
            interval: Duration::from_secs(config.keepalive_interval_secs),
            last_pulse: None,
            paused: false,
        }
    }

    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    // Fan modu değiştiğinde geri sayımı senkronize eder / Syncs countdown timer on fan mode change
    pub fn notify_mode_changed(&mut self, mode: FanMode, now: Instant) {
        match mode {
            FanMode::Auto => self.last_pulse = None,
            FanMode::Manual { .. } | FanMode::Curve { .. } | FanMode::MaxFan => {
                self.last_pulse = Some(now);
            }
        }
    }

    // Arayüzde gösterilecek güncel watchdog durumunu hesaplar / Computes UI-facing watchdog status
    pub fn status(&self, mode: FanMode, now: Instant) -> WatchdogState {
        if self.paused {
            return WatchdogState::Paused;
        }
        if mode == FanMode::Auto {
            return WatchdogState::Idle;
        }
        let remaining = match self.last_pulse {
            None => 0,
            Some(last) => {
                let elapsed = now.saturating_duration_since(last);
                self.interval.saturating_sub(elapsed).as_secs()
            }
        };
        WatchdogState::Active {
            next_pulse_secs: remaining,
        }
    }

    // Aralığa ulaşıldıysa Manual/MaxFan modunda nabız gönderir / Fires keep-alive pulse when due
    pub fn tick<B: BiosTransport>(
        &mut self,
        controller: &FanController<B>,
        now: Instant,
    ) -> Result<WatchdogTickOutcome, ServiceError> {
        let mode = controller.active_mode();
        if mode == FanMode::Auto {
            self.last_pulse = None;
            return Ok(WatchdogTickOutcome::Skipped);
        }
        if self.paused {
            return Ok(WatchdogTickOutcome::Skipped);
        }
        let is_due = self
            .last_pulse
            .is_none_or(|last| now.saturating_duration_since(last) >= self.interval);
        if !is_due {
            return Ok(WatchdogTickOutcome::Skipped);
        }
        let sent = controller.send_keepalive_pulse()?;
        if sent {
            self.last_pulse = Some(now);
            Ok(WatchdogTickOutcome::PulseSent)
        } else {
            Ok(WatchdogTickOutcome::Skipped)
        }
    }

    // Uyku sonrası gecikmeden yeniden senkronize eder / Immediate resync after sleep/hibernate wake
    pub fn force_resync<B: BiosTransport>(
        &mut self,
        controller: &FanController<B>,
        now: Instant,
    ) -> Result<WatchdogTickOutcome, ServiceError> {
        if self.paused || controller.active_mode() == FanMode::Auto {
            return Ok(WatchdogTickOutcome::Skipped);
        }
        let sent = controller.send_keepalive_pulse()?;
        if sent {
            self.last_pulse = Some(now);
            Ok(WatchdogTickOutcome::PulseSent)
        } else {
            Ok(WatchdogTickOutcome::Skipped)
        }
    }
}

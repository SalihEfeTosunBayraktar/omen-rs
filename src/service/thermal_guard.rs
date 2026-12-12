use crate::config::ThermalGuardConfig;
use crate::model::hardware::FanMode;
use crate::model::watchdog::{GuardDecision, ThermalGuardReason, ThermalGuardStatus};

// Otomatik aşırı ısınma ve fan durması güvenlik koruması / Automatic thermal runaway & fan stall failsafe
#[derive(Debug, Clone)]
pub struct ThermalGuard {
    config: ThermalGuardConfig,
    stall_ticks: u32,
    status: ThermalGuardStatus,
    readonly_alert_sent: bool,
}

impl ThermalGuard {
    pub fn new(config: ThermalGuardConfig) -> Self {
        let status = if config.enabled {
            ThermalGuardStatus::Monitoring
        } else {
            ThermalGuardStatus::Disabled
        };
        Self {
            config,
            stall_ticks: 0,
            status,
            readonly_alert_sent: false,
        }
    }

    pub fn status(&self) -> ThermalGuardStatus {
        self.status.clone()
    }

    pub fn reset(&mut self) {
        self.stall_ticks = 0;
        self.readonly_alert_sent = false;
        self.status = if self.config.enabled {
            ThermalGuardStatus::Monitoring
        } else {
            ThermalGuardStatus::Disabled
        };
    }

    // Salt okunur uyarı tekrarını aynı acil olayda tekil tutar / Deduplicates read-only alert per episode
    pub fn mark_readonly_alert(&mut self) -> bool {
        if self.readonly_alert_sent {
            return false;
        }
        self.readonly_alert_sent = true;
        true
    }

    // Donanım Maksimum Fan onaylandığında salt okunur bayrağını temizler / Clears read-only flag on engage
    pub fn confirm_engaged(&mut self) {
        self.readonly_alert_sent = false;
    }

    // Telemetri ve fan hızını değerlendirip acil Maksimum Fan veya bırakma kararı üretir / Evaluates one tick
    pub fn evaluate(
        &mut self,
        cpu_temp: Option<f32>,
        gpu_temp: Option<f32>,
        fan1_rpm: Option<u32>,
        fan2_rpm: Option<u32>,
        active_mode: FanMode,
    ) -> GuardDecision {
        if !self.config.enabled {
            self.stall_ticks = 0;
            self.readonly_alert_sent = false;
            self.status = ThermalGuardStatus::Disabled;
            return GuardDecision::None;
        }
        let stalled_temp =
            self.detect_stalled_temp(cpu_temp, gpu_temp, fan1_rpm, fan2_rpm, active_mode);
        self.update_stall_counter(stalled_temp.is_some());

        if let ThermalGuardStatus::Triggered { reason, temp_c } = self.status {
            return self.evaluate_while_triggered(
                (reason, temp_c),
                (cpu_temp, gpu_temp),
                stalled_temp,
                active_mode,
            );
        }
        if let Some((reason, temp_c)) = self.check_trigger(cpu_temp, gpu_temp, stalled_temp) {
            self.readonly_alert_sent = false;
            self.status = ThermalGuardStatus::Triggered { reason, temp_c };
            return GuardDecision::EngageMaxFan { reason, temp_c };
        }
        self.status = ThermalGuardStatus::Monitoring;
        GuardDecision::None
    }

    fn evaluate_while_triggered(
        &mut self,
        prev: (ThermalGuardReason, f32),
        temps: (Option<f32>, Option<f32>),
        stalled_temp: Option<f32>,
        active_mode: FanMode,
    ) -> GuardDecision {
        let (reason, prev_temp_c) = prev;
        let (cpu_temp, gpu_temp) = temps;
        if self.is_cooled_for_release(reason, cpu_temp, gpu_temp, stalled_temp.is_some()) {
            self.stall_ticks = 0;
            self.readonly_alert_sent = false;
            self.status = ThermalGuardStatus::Monitoring;
            return GuardDecision::ReleaseToSafeMode;
        }
        let temp_c = active_reason_temp(reason, cpu_temp, gpu_temp).unwrap_or(prev_temp_c);
        self.status = ThermalGuardStatus::Triggered { reason, temp_c };
        // Güvenli mod kalktığında, WMI geçici hata verdiğinde veya fan elle düşürüldüğünde yeniden dener / Retries until MaxFan
        if active_mode != FanMode::MaxFan {
            return GuardDecision::EngageMaxFan { reason, temp_c };
        }
        GuardDecision::None
    }

    fn check_trigger(
        &self,
        cpu_temp: Option<f32>,
        gpu_temp: Option<f32>,
        stalled_temp: Option<f32>,
    ) -> Option<(ThermalGuardReason, f32)> {
        if let Some(t) = cpu_temp.filter(|&v| v.is_finite() && v >= self.config.cpu_emergency_temp_c)
        {
            return Some((ThermalGuardReason::CpuOvertemp, t));
        }
        if let Some(t) = gpu_temp.filter(|&v| v.is_finite() && v >= self.config.gpu_emergency_temp_c)
        {
            return Some((ThermalGuardReason::GpuOvertemp, t));
        }
        if self.stall_ticks >= self.config.stall_consecutive_ticks {
            if let Some(t) = stalled_temp {
                return Some((ThermalGuardReason::FanStall, t));
            }
        }
        None
    }

    fn detect_stalled_temp(
        &self,
        cpu_temp: Option<f32>,
        gpu_temp: Option<f32>,
        fan1_rpm: Option<u32>,
        fan2_rpm: Option<u32>,
        _active_mode: FanMode,
    ) -> Option<f32> {
        let max_temp = max_sensor_temp(cpu_temp, gpu_temp)?;
        if max_temp < self.config.stall_temp_c {
            return None;
        }
        let thr = self.config.stall_rpm_threshold;
        let stalled = match (fan1_rpm, fan2_rpm) {
            (Some(f1), Some(f2)) => f1 < thr && f2 < thr,
            (Some(f1), None) => f1 < thr,
            (None, Some(f2)) => f2 < thr,
            (None, None) => false,
        };
        stalled.then_some(max_temp)
    }

    fn update_stall_counter(&mut self, stalled: bool) {
        if stalled {
            self.stall_ticks = self.stall_ticks.saturating_add(1);
        } else {
            self.stall_ticks = 0;
        }
    }

    fn is_cooled_for_release(
        &self,
        reason: ThermalGuardReason,
        cpu_temp: Option<f32>,
        gpu_temp: Option<f32>,
        stalled: bool,
    ) -> bool {
        if stalled || (cpu_temp.is_none() && gpu_temp.is_none()) {
            return false;
        }
        let hyst = self.config.release_hysteresis_c;
        let cpu_ok = cpu_temp.is_none_or(|t| t.is_finite() && t <= self.config.cpu_emergency_temp_c - hyst);
        let gpu_ok = gpu_temp.is_none_or(|t| t.is_finite() && t <= self.config.gpu_emergency_temp_c - hyst);
        if !cpu_ok || !gpu_ok {
            return false;
        }
        if reason == ThermalGuardReason::FanStall {
            let stall_release = self.config.stall_temp_c - hyst;
            return max_sensor_temp(cpu_temp, gpu_temp).is_some_and(|t| t <= stall_release);
        }
        true
    }
}

fn max_sensor_temp(cpu_temp: Option<f32>, gpu_temp: Option<f32>) -> Option<f32> {
    match (
        cpu_temp.filter(|v| v.is_finite()),
        gpu_temp.filter(|v| v.is_finite()),
    ) {
        (Some(c), Some(g)) => Some(c.max(g)),
        (Some(c), None) => Some(c),
        (None, Some(g)) => Some(g),
        (None, None) => None,
    }
}

fn active_reason_temp(
    reason: ThermalGuardReason,
    cpu_temp: Option<f32>,
    gpu_temp: Option<f32>,
) -> Option<f32> {
    match reason {
        ThermalGuardReason::CpuOvertemp => cpu_temp.filter(|v| v.is_finite()),
        ThermalGuardReason::GpuOvertemp => gpu_temp.filter(|v| v.is_finite()),
        ThermalGuardReason::FanStall => max_sensor_temp(cpu_temp, gpu_temp),
    }
}

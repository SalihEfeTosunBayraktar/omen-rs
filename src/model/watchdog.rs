use serde::{Deserialize, Serialize};

// EC 120 saniyelik zaman aşımı koruyucu durumu / EC 120s watchdog heartbeat status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchdogState {
    Idle,
    Active { next_pulse_secs: u64 },
    Paused,
}

// Tek bir watchdog döngüsü sonucu / Result of a single watchdog tick evaluation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogTickOutcome {
    Skipped,
    PulseSent,
}

// Acil termal koruma tetiklenme nedeni / Reason emergency thermal guard engaged
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThermalGuardReason {
    CpuOvertemp,
    GpuOvertemp,
    FanStall,
}

// Otomatik termal koruma anlık durumu / Automatic thermal runaway failsafe status
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ThermalGuardStatus {
    Monitoring,
    Triggered {
        reason: ThermalGuardReason,
        temp_c: f32,
    },
    Disabled,
}

impl ThermalGuardStatus {
    // Acil termal korumanın etkin tetiklenmiş durumda olup olmadığını bildirir / Reports triggered state
    pub fn is_triggered(&self) -> bool {
        matches!(self, Self::Triggered { .. })
    }
}

// Termal koruma değerlendirme kararı / Action decision emitted by ThermalGuard::evaluate
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuardDecision {
    None,
    EngageMaxFan {
        reason: ThermalGuardReason,
        temp_c: f32,
    },
    ReleaseToSafeMode,
}

use std::time::{Duration, Instant};

use crate::config::MemoryConfig;

// Çalışma kümesi kırpma zamanlamasını yönetir / Schedules startup and tray-hidden working-set trims
#[derive(Debug, Clone)]
pub struct MemoryTrimScheduler {
    started_at: Instant,
    startup_trimmed: bool,
    last_hidden_trim: Option<Instant>,
}

impl MemoryTrimScheduler {
    pub fn new(started_at: Instant) -> Self {
        Self {
            started_at,
            startup_trimmed: false,
            last_hidden_trim: None,
        }
    }

    // İlk açılış ısınma süresi dolunca tek seferlik kırpma tetikler / One-shot post-startup trim
    pub fn should_trim_startup(&mut self, now: Instant, cfg: &MemoryConfig) -> bool {
        if self.startup_trimmed || cfg.trim_on_startup_secs == 0 {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.started_at);
        if elapsed >= Duration::from_secs(cfg.trim_on_startup_secs) {
            self.startup_trimmed = true;
            return true;
        }
        false
    }

    // Pencere tepsiye gizlendiğinde kırpma gerekip gerekmediğini döner / Checks trim on tray hide
    pub fn on_window_hidden(&mut self, now: Instant, cfg: &MemoryConfig) -> bool {
        if !cfg.trim_on_hide {
            return false;
        }
        self.last_hidden_trim = Some(now);
        true
    }

    // Pencere gizliyken seyrek periyodik kırpma zamanını denetler / Checks periodic trim while hidden
    pub fn should_trim_while_hidden(&mut self, now: Instant, cfg: &MemoryConfig) -> bool {
        if !cfg.trim_on_hide || cfg.hidden_trim_interval_secs == 0 {
            return false;
        }
        let interval = Duration::from_secs(cfg.hidden_trim_interval_secs);
        let due = self
            .last_hidden_trim
            .is_none_or(|prev| now.saturating_duration_since(prev) >= interval);
        if due {
            self.last_hidden_trim = Some(now);
        }
        due
    }
}

// Geçerli omen-rs sürecinin çalışma kümesi belleğini Win32 API ile ölçer / Zero-overhead Win32 RAM query
#[cfg(windows)]
pub fn measure_self_ram_mb(bytes_per_mb: f64) -> f64 {
    use std::mem::size_of;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    if bytes_per_mb <= 0.0 {
        return 0.0;
    }
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, cb) };
    if ok.as_bool() {
        (counters.WorkingSetSize as f64) / bytes_per_mb
    } else {
        0.0
    }
}

#[cfg(not(windows))]
pub fn measure_self_ram_mb(_bytes_per_mb: f64) -> f64 {
    0.0
}

// Kullanılmayan soğuk bellek sayfalarını işletim sistemine geri verir / Trims unused working-set pages
#[cfg(windows)]
pub fn trim_working_set() -> bool {
    use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;

    unsafe { K32EmptyWorkingSet(GetCurrentProcess()).as_bool() }
}

#[cfg(not(windows))]
pub fn trim_working_set() -> bool {
    false
}

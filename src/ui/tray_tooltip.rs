use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::MemoryConfig;
use crate::hardware::memory::{trim_working_set, MemoryTrimScheduler};
use crate::model::hardware::FanMode;
use crate::model::telemetry::MonitorSnapshot;
#[cfg(windows)]
use crate::ui::hide_settle::{post_hidden_paint_flush, read_window_thread_cpu_ms};
#[cfg(windows)]
use crate::ui::tray_win32_menu::{TraySharedState, WM_TRAY_UPDATE_TIP};
#[cfg(windows)]
use crate::ui::tray_win32_wake::is_hwnd_hidden_or_iconic;

const TOOLTIP_SEPARATOR: &str = " · ";
const CELSIUS_SUFFIX: &str = "°C";
pub const HIDDEN_UI_SPIN_THRESHOLD_MS: u64 = 200;
pub const HIDDEN_UI_SPIN_MAX_GAP_MS: u64 = 12_000;

// Arka plan iş parçacığının tepsi ipucu biçimlendirmesi için yerelleştirilmiş şablon / Tooltip i18n template
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayTooltipTemplate {
    pub brand: String,
    pub cpu: String,
    pub gpu: String,
    pub na: String,
    pub mode_auto: String,
    pub mode_manual: String,
    pub mode_curve: String,
    pub mode_max: String,
}

impl TrayTooltipTemplate {
    // Canlı anlık görüntüden tepsi ipucu metni üretir / Formats tray tooltip from live monitor snapshot
    pub fn format(&self, monitor: &MonitorSnapshot, mode: FanMode) -> String {
        let cpu_temp = monitor.telemetry.cpu.temp_celsius;
        let gpu_temp = monitor.telemetry.gpu.as_ref().and_then(|g| g.temp_celsius);
        self.format_parts(cpu_temp, gpu_temp, mode)
    }

    // Sıcaklık değerleri ve fan modundan tek kaynaklı ipucu metni üretir / Single-source tooltip formatter
    pub fn format_parts(&self, cpu_temp: Option<f32>, gpu_temp: Option<u32>, mode: FanMode) -> String {
        let cpu_val = cpu_temp.map_or_else(|| self.na.clone(), |t| format!("{t:.0}{CELSIUS_SUFFIX}"));
        let gpu_val = gpu_temp.map_or_else(|| self.na.clone(), |t| format!("{t}{CELSIUS_SUFFIX}"));
        let mode_lbl = match mode {
            FanMode::Auto => &self.mode_auto,
            FanMode::Manual { .. } => &self.mode_manual,
            FanMode::Curve { .. } => &self.mode_curve,
            FanMode::MaxFan => &self.mode_max,
        };
        format!(
            "{}{TOOLTIP_SEPARATOR}{} {cpu_val}{TOOLTIP_SEPARATOR}{} {gpu_val}{TOOLTIP_SEPARATOR}{mode_lbl}",
            self.brand, self.cpu, self.gpu
        )
    }
}

// Pencere gizliyken GPU uyandırmadan tepsi ipucunu güncelleyen iş parçacığı güvenli köprü / Headless tray tip updater
#[derive(Clone)]
pub struct TrayTooltipUpdater {
    #[cfg(windows)]
    hwnd_raw: isize,
    #[cfg(windows)]
    shared: Arc<Mutex<TraySharedState>>,
    template: Arc<Mutex<TrayTooltipTemplate>>,
    last_sent: Arc<Mutex<String>>,
}

impl TrayTooltipUpdater {
    #[cfg(windows)]
    pub(crate) fn new(
        hwnd_raw: isize,
        shared: Arc<Mutex<TraySharedState>>,
        template: TrayTooltipTemplate,
    ) -> Self {
        Self {
            hwnd_raw,
            shared,
            template: Arc::new(Mutex::new(template)),
            last_sent: Arc::new(Mutex::new(String::new())),
        }
    }

    pub fn update_template(&self, template: TrayTooltipTemplate) {
        if let Ok(mut guard) = self.template.lock() {
            if *guard != template {
                *guard = template;
            }
        }
    }

    // Yalnız metin değiştiyse Win32 tepsi penceresine WM_TRAY_UPDATE_TIP yollar / Posts tip update if changed
    pub fn push_snapshot(&self, monitor: &MonitorSnapshot, mode: FanMode) {
        let text = match self.template.lock() {
            Ok(tpl) => tpl.format(monitor, mode),
            Err(_) => return,
        };
        if let Ok(mut last) = self.last_sent.lock() {
            if *last == text {
                return;
            }
            *last = text.clone();
        }
        self.post_win32_tooltip(text);
    }

    #[cfg(windows)]
    fn post_win32_tooltip(&self, text: String) {
        use std::ffi::c_void;
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

        if self.hwnd_raw == 0 {
            return;
        }
        if let Ok(mut guard) = self.shared.lock() {
            guard.tooltip = text;
        }
        unsafe {
            let _ = PostMessageW(
                HWND(self.hwnd_raw as *mut c_void),
                WM_TRAY_UPDATE_TIP,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }

    #[cfg(not(windows))]
    fn post_win32_tooltip(&self, _text: String) {}
}

// Gizli pencerede ardışık iki örnek arasında UI iş parçacığı boşa dönüyorsa true döner / Detects hidden UI busy-spin
pub fn should_flush_hidden_ui_spin(
    prev_cpu_ms: Option<u64>,
    curr_cpu_ms: u64,
    elapsed: Duration,
) -> bool {
    let Some(prev) = prev_cpu_ms else {
        return false;
    };
    if elapsed > Duration::from_millis(HIDDEN_UI_SPIN_MAX_GAP_MS) {
        return false;
    }
    curr_cpu_ms.saturating_sub(prev) >= HIDDEN_UI_SPIN_THRESHOLD_MS
}

// Pencere gizli durumunu, tepsi ipucu aktarımını ve gizli bellek kırpmasını birleştirir / Hidden-mode worker helper
pub struct WorkerHiddenState {
    window_hidden: Arc<AtomicBool>,
    main_hwnd: Option<Arc<AtomicIsize>>,
    last_ui_cpu_sample: Option<(Instant, u64)>,
    trim_scheduler: MemoryTrimScheduler,
    tooltip_updater: Option<TrayTooltipUpdater>,
}

impl WorkerHiddenState {
    pub fn new(
        window_hidden: Arc<AtomicBool>,
        tooltip_updater: Option<TrayTooltipUpdater>,
    ) -> Self {
        Self {
            window_hidden,
            main_hwnd: None,
            last_ui_cpu_sample: None,
            trim_scheduler: MemoryTrimScheduler::new(Instant::now()),
            tooltip_updater,
        }
    }

    // İşçi için kendi atomik gizlilik bayrağıyla durum oluşturur / Creates worker-owned hidden state
    pub fn from_initial_hidden(
        hidden: bool,
        tooltip_updater: Option<TrayTooltipUpdater>,
    ) -> Self {
        Self::new(Arc::new(AtomicBool::new(hidden)), tooltip_updater)
    }

    // Gizli pencere spin koruması için ana HWND referansını bağlar / Attaches main HWND for spin guard
    pub fn with_main_hwnd(mut self, main_hwnd: Arc<AtomicIsize>) -> Self {
        self.main_hwnd = Some(main_hwnd);
        self
    }

    pub fn visible_default() -> Self {
        Self::new(Arc::new(AtomicBool::new(false)), None)
    }

    pub fn is_hidden(&self) -> bool {
        self.window_hidden.load(Ordering::Relaxed)
    }

    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.window_hidden)
    }

    // Pencere görünürken önceki gizli-CPU örneğini sıfırlar / Resets hidden CPU sample while visible
    pub fn on_visible_snapshot(&mut self) {
        self.last_ui_cpu_sample = None;
    }

    // Pencere gizliyken GPU çerçevesi çizmeden tepsi ipucunu günceller, spin korur ve seyrek kırpar / Idle hidden tick
    pub fn on_hidden_snapshot(
        &mut self,
        monitor: &MonitorSnapshot,
        mode: FanMode,
        memory_cfg: &MemoryConfig,
        now: Instant,
    ) {
        if let Some(updater) = self.tooltip_updater.as_ref() {
            updater.push_snapshot(monitor, mode);
        }
        self.guard_hidden_ui_spin(now);
        if self.trim_scheduler.should_trim_while_hidden(now, memory_cfg) {
            let _ = trim_working_set();
        }
    }

    // Gizli pencerede geç Win32 olayı eframe'i ControlFlow::Poll'a kilitlediyse tek WM_PAINT ile Wait'e döndürür / Self-healing spin guard
    #[cfg(windows)]
    fn guard_hidden_ui_spin(&mut self, now: Instant) {
        let Some(hwnd) = self.main_hwnd.as_ref().map(|h| h.load(Ordering::Relaxed)) else {
            return;
        };
        if !is_hwnd_hidden_or_iconic(hwnd) {
            self.last_ui_cpu_sample = None;
            return;
        }
        let Some(curr_cpu_ms) = read_window_thread_cpu_ms(hwnd) else {
            self.last_ui_cpu_sample = None;
            return;
        };
        let (prev_cpu_ms, elapsed) = match self.last_ui_cpu_sample {
            Some((prev_t, prev_ms)) => (Some(prev_ms), now.saturating_duration_since(prev_t)),
            None => (None, Duration::ZERO),
        };
        if should_flush_hidden_ui_spin(prev_cpu_ms, curr_cpu_ms, elapsed) {
            let _ = post_hidden_paint_flush(hwnd);
            self.last_ui_cpu_sample = None;
            return;
        }
        self.last_ui_cpu_sample = Some((now, curr_cpu_ms));
    }

    #[cfg(not(windows))]
    fn guard_hidden_ui_spin(&mut self, _now: Instant) {}
}

use std::sync::atomic::{AtomicBool, AtomicIsize};
use std::sync::Arc;

use crate::config::theme::ThemeConfig;
use crate::ui::actions::{NavTab, UiAction};
use crate::ui::state::{ActionFeedback, FeedbackOrigin, UiState, WorkerCommand};
use crate::ui::tray_icon::build_tray_icon_rgba;
use crate::ui::tray_tooltip::{TrayTooltipTemplate, TrayTooltipUpdater};
#[cfg(windows)]
use crate::ui::tray_win32::{Win32TrayHandle, Win32TrayWakeRefs};
use crate::ui::worker_handle::EndSessionHandback;

pub const TOOLTIP_BUFFER_LEN: usize = 128;
pub const MAX_TOOLTIP_UTF16_CHARS: usize = 127;

// Sistem tepsisi etkileşim olayları / System tray user interaction events
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ShowWindow,
    ShowFromTrayClick,
    HideWindow,
    SetFanAuto,
    SetMaxFan,
    Exit,
}

// Yerelleştirilmiş sistem tepsisi menü etiketleri / Localized tray popup menu labels
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TrayLabels {
    pub toggle: String,
    pub fan_auto: String,
    pub max_fan: String,
    pub exit: String,
}

impl TrayLabels {
    pub fn from_state(state: &UiState) -> Self {
        Self {
            toggle: state.text("tray.menu_toggle").to_string(),
            fan_auto: state.text("tray.menu_fan_auto").to_string(),
            max_fan: state.text("tray.menu_max_fan").to_string(),
            exit: state.text("tray.menu_exit").to_string(),
        }
    }
}

// Tepsi olayının güvenli yönlendirme sonucu / Safe routing outcome for a tray event
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TrayDispatch {
    pub worker_cmd: Option<WorkerCommand>,
    pub reveal_window: bool,
    pub from_tray_click: bool,
    pub hide_window: bool,
    pub request_exit: bool,
}

// Canlı sıcaklık ve fan modundan sistem tepsisi ipucu metni oluşturur / Formats live tray tooltip
pub fn format_tray_tooltip(state: &UiState) -> String {
    let cpu_temp = state.snapshot.as_ref().and_then(|s| s.telemetry.cpu.temp_celsius);
    let gpu_temp = state
        .snapshot
        .as_ref()
        .and_then(|s| s.telemetry.gpu.as_ref())
        .and_then(|g| g.temp_celsius);
    build_tooltip_template(state).format_parts(cpu_temp, gpu_temp, state.active_fan_mode)
}

// İpucu metnini UTF-16 vekil çiftini bölmeden 127 karaktere kırpar / Safely encodes 127-char UTF-16 tip
pub fn encode_tooltip_utf16(text: &str) -> [u16; TOOLTIP_BUFFER_LEN] {
    let mut out = [0u16; TOOLTIP_BUFFER_LEN];
    let mut idx = 0usize;
    for ch in text.chars() {
        let mut units = [0u16; 2];
        let encoded = ch.encode_utf16(&mut units);
        if idx + encoded.len() > MAX_TOOLTIP_UTF16_CHARS {
            break;
        }
        out[idx..idx + encoded.len()].copy_from_slice(encoded);
        idx += encoded.len();
    }
    out
}

// Tepsi komutunu Güvenli Mod, yönetici yetkisi ve OGH onayı kapılarından geçirir / Safe tray routing
pub fn route_tray_event(state: &mut UiState, event: TrayEvent) -> TrayDispatch {
    match event {
        TrayEvent::ShowWindow => TrayDispatch { reveal_window: true, ..Default::default() },
        TrayEvent::ShowFromTrayClick => TrayDispatch {
            reveal_window: true,
            from_tray_click: true,
            ..Default::default()
        },
        TrayEvent::HideWindow => TrayDispatch { hide_window: true, ..Default::default() },
        TrayEvent::Exit => TrayDispatch { request_exit: true, ..Default::default() },
        TrayEvent::SetFanAuto => route_fan_write(state, UiAction::ApplyFanAuto),
        TrayEvent::SetMaxFan => route_fan_write(state, UiAction::SetMaxFan(true)),
    }
}

fn route_fan_write(state: &mut UiState, action: UiAction) -> TrayDispatch {
    if !state.is_safe_mode() && !state.elevated {
        state.feedback = Some(ActionFeedback::err("error.access_denied", None, FeedbackOrigin::Elevation));
        state.set_tab(NavTab::Main);
        return TrayDispatch { reveal_window: true, ..Default::default() };
    }
    match state.try_translate_write(&action) {
        Some(cmd) => TrayDispatch { worker_cmd: Some(cmd), ..Default::default() },
        None => {
            state.set_tab(NavTab::Main);
            TrayDispatch { reveal_window: true, ..Default::default() }
        }
    }
}

// Platforma özgü tepsi arka ucunu sarmalayan tutamaç / Platform-abstracted tray handle
pub struct TrayHandle {
    #[cfg(windows)]
    inner: Win32TrayHandle,
    last_tooltip: String,
    last_labels: TrayLabels,
}

impl TrayHandle {
    #[cfg(windows)]
    pub fn spawn(
        theme: &ThemeConfig,
        labels: TrayLabels,
        tooltip: String,
        repaint_ctx: Option<egui::Context>,
        main_hwnd: Arc<AtomicIsize>,
        window_hidden: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let (rgba, width, height) = build_tray_icon_rgba(theme);
        let wake = Win32TrayWakeRefs { main_hwnd, window_hidden };
        let inner = Win32TrayHandle::spawn(
            rgba,
            width,
            height,
            labels.clone(),
            tooltip.clone(),
            repaint_ctx,
            wake,
        )?;
        Ok(Self { inner, last_tooltip: tooltip, last_labels: labels })
    }

    #[cfg(not(windows))]
    pub fn spawn(
        _theme: &ThemeConfig,
        _labels: TrayLabels,
        _tooltip: String,
        _repaint_ctx: Option<egui::Context>,
        _main_hwnd: Arc<AtomicIsize>,
        _window_hidden: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        Err("system tray is only supported on Windows".into())
    }

    pub fn try_recv(&self) -> Option<TrayEvent> {
        #[cfg(windows)]
        {
            self.inner.try_recv()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    // Tepsi simgesinin etkin bir görev çubuğuna kayıtlı olup olmadığını bildirir / Reports active tray icon
    pub fn is_icon_registered(&self) -> bool {
        #[cfg(windows)]
        {
            self.inner.is_icon_registered()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn update_tooltip(&mut self, tooltip: String) {
        if self.last_tooltip == tooltip {
            return;
        }
        self.last_tooltip = tooltip.clone();
        #[cfg(windows)]
        self.inner.set_tooltip(tooltip);
    }

    pub fn update_labels(&mut self, labels: TrayLabels) {
        if self.last_labels == labels {
            return;
        }
        self.last_labels = labels.clone();
        #[cfg(windows)]
        self.inner.set_labels(labels);
    }

    // Oturum kapanışı (WM_ENDSESSION) işçi devir kancasını tepsi penceresine bağlar / Attaches shutdown hook
    pub fn set_shutdown_hook(&self, hook: EndSessionHandback) {
        #[cfg(windows)]
        self.inner.set_shutdown_hook(hook);
        #[cfg(not(windows))]
        let _ = hook;
    }

    // Arka plan iş parçacığına güvenli tepsi ipucu güncelleyici üretir / Builds thread-safe tip updater
    #[cfg(windows)]
    pub fn build_tooltip_updater(&self, template: TrayTooltipTemplate) -> Option<TrayTooltipUpdater> {
        let (hwnd_raw, shared) = self.inner.raw_tooltip_parts();
        Some(TrayTooltipUpdater::new(hwnd_raw, shared, template))
    }

    #[cfg(not(windows))]
    pub fn build_tooltip_updater(&self, _template: TrayTooltipTemplate) -> Option<TrayTooltipUpdater> {
        None
    }
}

// Aktif dil için tepsi ipucu şablonu üretir / Builds localized tray tooltip template from UI state
pub fn build_tooltip_template(state: &UiState) -> TrayTooltipTemplate {
    TrayTooltipTemplate {
        brand: state.text("tray.tooltip_brand").to_string(),
        cpu: state.text("tray.tooltip_cpu").to_string(),
        gpu: state.text("tray.tooltip_gpu").to_string(),
        na: state.text("tray.tooltip_na").to_string(),
        mode_auto: state.text("fan.mode_auto").to_string(),
        mode_manual: state.text("fan.mode_manual").to_string(),
        mode_curve: state.text("fan.mode_curve").to_string(),
        mode_max: state.text("fan.mode_max").to_string(),
    }
}

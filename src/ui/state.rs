use crate::config::{ConfigBundle, UserSettings};
use crate::model::fan_curve::FanCurveConfig;
use crate::model::hardware::{FanMode, SavedFanMode, ThermalProfile};
use crate::model::telemetry::MonitorSnapshot;
use crate::model::watchdog::ThermalGuardStatus;
use crate::service::curve_evaluator::select_sensor_temp;
pub use crate::ui::actions::{translate_write_action, NavTab, ScreenshotPreviewMode, UiAction};
pub use crate::ui::profile_state::ProfileBarState;
pub use crate::ui::worker::{
    feedback_from_service_error, is_feedback_resolved, measure_self_ram_mb, ActionFeedback,
    FeedbackOrigin, WorkerCommand, WorkerEvent, WorkerHandle, WorkerSnapshot,
};

// Saf ve test edilebilir arayüz durum makinesi / Pure, unit-testable desktop UI state machine
pub struct UiState {
    pub bundle: ConfigBundle,
    pub active_tab: NavTab,
    pub snapshot: Option<MonitorSnapshot>,
    pub self_ram_mb: f64,
    pub elevated: bool,
    pub active_fan_mode: FanMode,
    pub selected_profile: ThermalProfile,
    pub manual_cpu_level: u8,
    pub manual_gpu_level: u8,
    pub link_manual_fans: bool,
    pub fan_curve: FanCurveConfig,
    pub dragging_curve_point: Option<usize>,
    pub profile_ui: ProfileBarState,
    pub draft_settings: UserSettings,
    pub pending_ogh_action: Option<WorkerCommand>,
    pub feedback: Option<ActionFeedback>,
    pub settings_feedback: Option<ActionFeedback>,
    pub theme_dirty: bool,
    pub screenshot_mode: bool,
    pub screenshot_preview_override: Option<FanMode>,
}

impl UiState {
    pub fn new(bundle: ConfigBundle) -> Self {
        let min_level = bundle.app.fan_safety.fallback_min_level;
        let max_level = bundle.app.fan_safety.fallback_max_level;
        let (manual_cpu_level, manual_gpu_level) = match bundle.user_settings.saved_fan_mode {
            SavedFanMode::Manual { cpu_level, gpu_level } => {
                (cpu_level.clamp(min_level, max_level), gpu_level.clamp(min_level, max_level))
            }
            _ => (min_level, min_level),
        };
        let selected_profile = bundle.user_settings.saved_thermal_profile;
        let draft_settings = bundle.user_settings.clone();
        let fan_curve = bundle.user_settings.fan_curve.clone();
        Self {
            bundle,
            active_tab: NavTab::Main,
            snapshot: None,
            self_ram_mb: 0.0,
            elevated: false,
            active_fan_mode: FanMode::Auto,
            selected_profile,
            manual_cpu_level,
            manual_gpu_level,
            link_manual_fans: true,
            fan_curve,
            dragging_curve_point: None,
            profile_ui: ProfileBarState::default(),
            draft_settings,
            pending_ogh_action: None,
            feedback: None,
            settings_feedback: None,
            theme_dirty: true,
            screenshot_mode: false,
            screenshot_preview_override: None,
        }
    }

    pub fn language(&self) -> &str {
        &self.bundle.user_settings.language
    }

    pub fn is_dark(&self) -> bool {
        self.bundle.theme.is_dark(&self.bundle.user_settings.theme)
    }

    pub fn active_theme_id(&self) -> &str {
        self.bundle.theme.resolve_name(&self.bundle.user_settings.theme)
    }

    pub fn is_safe_mode(&self) -> bool {
        self.bundle.user_settings.safe_mode
    }

    pub fn has_ogh_conflict(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| s.coexistence.conflict_detected)
    }

    // Ana görünümde koşullu uyarı veya geri bildirim şeridi görünürlüğünü bildirir / Checks active banner
    pub fn has_main_banner(&self) -> bool {
        let guard_triggered = self.snapshot.as_ref().is_some_and(|s| {
            matches!(s.thermal_guard_status, ThermalGuardStatus::Triggered { .. })
        });
        let non_admin = self.snapshot.is_some() && !self.elevated;
        guard_triggered || non_admin || self.pending_ogh_action.is_some() || self.feedback.is_some()
    }

    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        self.bundle.i18n.text(self.language(), key)
    }

    // Aktif anakart fan tablosu veya güvenli varsayılan sınırlar / Active valid manual fan bounds
    pub fn fan_bounds(&self) -> (u8, u8) {
        let safety = &self.bundle.app.fan_safety;
        self.snapshot
            .as_ref()
            .and_then(|s| s.hardware.as_ref())
            .and_then(|h| h.fan_table.as_ref())
            .map_or((safety.fallback_min_level, safety.fallback_max_level), |t| {
                (t.min_level, t.max_level)
            })
    }

    // Seçili eğri sensörünün anlık sıcaklığını döndürür / Returns live temp for selected curve sensor
    pub fn live_curve_temp(&self) -> Option<f32> {
        let tel = &self.snapshot.as_ref()?.telemetry;
        let cpu = tel.cpu.temp_celsius;
        let gpu = tel.gpu.as_ref().and_then(|g| g.temp_celsius.map(|v| v as f32));
        select_sensor_temp(self.fan_curve.sensor, cpu, gpu)
    }

    pub fn set_tab(&mut self, tab: NavTab) {
        self.active_tab = tab;
    }

    pub fn toggle_theme(&mut self) {
        let next = self
            .bundle
            .theme
            .next_theme(&self.bundle.user_settings.theme)
            .to_string();
        self.set_theme(&next);
    }

    pub fn set_theme(&mut self, theme_name: &str) {
        let canonical = self.bundle.theme.resolve_name(theme_name).to_string();
        self.bundle.user_settings.theme = canonical.clone();
        self.draft_settings.theme = canonical;
        self.theme_dirty = true;
    }

    pub fn set_language(&mut self, lang: &str) {
        self.bundle.user_settings.language = lang.to_string();
        self.draft_settings.language = lang.to_string();
    }

    pub fn set_safe_mode_local(&mut self, enabled: bool) {
        self.bundle.user_settings.safe_mode = enabled;
        self.draft_settings.safe_mode = enabled;
        if enabled {
            self.pending_ogh_action = None;
        } else {
            self.clear_resolved_feedback();
        }
    }

    // Arka plan olayını duruma işler / Ingests a background worker event into UI state
    pub fn ingest_event(&mut self, event: WorkerEvent) {
        match event {
            WorkerEvent::Snapshot(snap) => {
                self.elevated = snap.elevated;
                self.self_ram_mb = snap.self_ram_mb;
                self.active_fan_mode = self
                    .screenshot_preview_override
                    .unwrap_or(snap.active_fan_mode);
                if !snap.monitor.coexistence.conflict_detected {
                    self.pending_ogh_action = None;
                }
                self.snapshot = Some(snap.monitor);
                let (min, max) = self.fan_bounds();
                self.manual_cpu_level = self.manual_cpu_level.clamp(min, max);
                self.manual_gpu_level = self.manual_gpu_level.clamp(min, max);
                self.clear_resolved_feedback();
            }
            WorkerEvent::CommandResult(fb) => self.feedback = Some(fb),
        }
    }

    // Çözülen durumlara bağlı bayat uyarı şeritlerini otomatik temizler / Clears resolved error banners
    pub(crate) fn clear_resolved_feedback(&mut self) {
        let Some(fb) = self.feedback.as_ref() else {
            return;
        };
        let guard_ok = self.snapshot.as_ref().is_some_and(|s| {
            matches!(s.thermal_guard_status, ThermalGuardStatus::Monitoring)
        });
        if is_feedback_resolved(fb, self.has_ogh_conflict(), self.elevated, self.is_safe_mode(), guard_ok) {
            self.feedback = None;
        }
    }

    // Güvenli mod ve OGH çakışma onayı denetimiyle yazma komutu üretir / Gates hardware writes
    pub fn try_translate_write(&mut self, action: &UiAction) -> Option<WorkerCommand> {
        if self.is_safe_mode() {
            self.feedback = Some(ActionFeedback::err(
                "error.safe_mode_blocked",
                None,
                FeedbackOrigin::SafeMode,
            ));
            return None;
        }
        let cmd = translate_write_action(
            action,
            &mut self.selected_profile,
            &self.fan_curve,
            &self.bundle.app.fan_curve,
        )?;
        if self.bundle.user_settings.confirm_ogh_override && self.has_ogh_conflict() {
            self.pending_ogh_action = Some(cmd);
            return None;
        }
        Some(cmd)
    }

    pub fn confirm_pending_ogh_action(&mut self) -> Option<WorkerCommand> {
        if self.is_safe_mode() {
            self.pending_ogh_action = None;
            self.feedback = Some(ActionFeedback::err(
                "error.safe_mode_blocked",
                None,
                FeedbackOrigin::SafeMode,
            ));
            return None;
        }
        self.pending_ogh_action.take()
    }

    pub fn cancel_pending_ogh_action(&mut self) {
        self.pending_ogh_action = None;
    }
}

pub(crate) fn ok_feedback(key: &str) -> ActionFeedback {
    ActionFeedback::ok(key, None, FeedbackOrigin::General)
}

pub(crate) fn ok_feedback_with_detail(key: &str, detail: Option<String>) -> ActionFeedback {
    ActionFeedback::ok(key, detail, FeedbackOrigin::General)
}

pub(crate) fn err_feedback(key: &str, detail: Option<String>) -> ActionFeedback {
    ActionFeedback::err(key, detail, FeedbackOrigin::General)
}

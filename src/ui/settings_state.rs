use crate::config::UserSettings;
use crate::model::hardware::SavedFanMode;
use crate::ui::profile_state::ProfileBarState;
use crate::ui::state::{err_feedback, UiState, WorkerCommand};

impl UiState {
    // Hızlı tema/dil/güvenli mod değişikliklerini kalıcı kaydeder / Persists quick UI preference changes
    pub fn persist_quick_change(&mut self) {
        let _ = self.bundle.save_user_settings();
    }

    // Eğri grafiği genişletme durumunu değiştirir / Toggles curve graph expanded preference
    pub fn toggle_curve_chart_expanded(&mut self) {
        let next = !self.bundle.user_settings.curve_chart_expanded;
        self.bundle.user_settings.curve_chart_expanded = next;
        self.draft_settings.curve_chart_expanded = next;
    }

    // Açılışta otomatik uygulama tercihini hemen kaydeder / Persists auto-apply startup toggle immediately
    pub fn set_auto_apply_on_startup(&mut self, enabled: bool) -> Result<(), String> {
        self.bundle.user_settings.auto_apply_on_startup = enabled;
        self.draft_settings.auto_apply_on_startup = enabled;
        self.persist_settings().map(|_| ())
    }

    // OGH çakışma onayı tercihini hemen kaydeder / Persists OGH override confirmation toggle immediately
    pub fn set_confirm_ogh_override(&mut self, enabled: bool) -> Result<(), String> {
        self.bundle.user_settings.confirm_ogh_override = enabled;
        self.draft_settings.confirm_ogh_override = enabled;
        if !enabled {
            self.pending_ogh_action = None;
        }
        self.persist_settings().map(|_| ())
    }

    // Yenileme aralığını sınırlandırıp hemen kaydeder / Clamps and persists refresh interval immediately
    pub fn set_refresh_interval(&mut self, refresh_ms: u64) -> Result<u64, String> {
        let polling = &self.bundle.app.polling;
        let clamped = refresh_ms.clamp(polling.min_refresh_ms, polling.max_refresh_ms);
        self.bundle.user_settings.refresh_ms = clamped;
        self.draft_settings.refresh_ms = clamped;
        self.persist_settings()
    }

    // Uygulanan termal profil veya fan modunu user_settings.toml'a kalıcı yazar / Persists applied mode
    pub fn persist_applied_command(&mut self, cmd: &WorkerCommand) {
        let changed = match cmd {
            WorkerCommand::SetThermalProfile(profile) => {
                self.set_saved_profile(*profile);
                true
            }
            WorkerCommand::SetFanAuto { restore_profile } => {
                self.set_optional_profile(*restore_profile);
                self.set_saved_fan_mode(SavedFanMode::Auto);
                true
            }
            WorkerCommand::SetFanManual { cpu_level, gpu_level } => {
                self.set_saved_fan_mode(SavedFanMode::Manual {
                    cpu_level: *cpu_level,
                    gpu_level: *gpu_level,
                });
                true
            }
            WorkerCommand::ApplyFanCurve { curve } => {
                self.bundle.user_settings.fan_curve = curve.clone();
                self.draft_settings.fan_curve = curve.clone();
                self.set_saved_fan_mode(SavedFanMode::Curve);
                true
            }
            WorkerCommand::SetMaxFan { enabled, restore_profile } => {
                self.set_optional_profile(*restore_profile);
                let mode = if *enabled { SavedFanMode::MaxFan } else { SavedFanMode::Auto };
                self.set_saved_fan_mode(mode);
                true
            }
            WorkerCommand::SetBacklight(on) => {
                self.set_saved_backlight(*on);
                true
            }
            _ => false,
        };
        if changed {
            self.persist_quick_change();
        }
    }

    fn set_saved_profile(&mut self, profile: crate::model::hardware::ThermalProfile) {
        self.bundle.user_settings.saved_thermal_profile = profile;
        self.draft_settings.saved_thermal_profile = profile;
    }

    fn set_optional_profile(&mut self, profile: Option<crate::model::hardware::ThermalProfile>) {
        if let Some(p) = profile {
            self.set_saved_profile(p);
        }
    }

    fn set_saved_fan_mode(&mut self, mode: SavedFanMode) {
        self.bundle.user_settings.saved_fan_mode = mode;
        self.draft_settings.saved_fan_mode = mode;
    }

    // Taslak ayarları uygular ve diske kalıcı kaydeder / Applies and persists draft user settings
    pub fn save_draft_settings(&mut self) -> Result<u64, String> {
        self.sync_profiles_to_draft();
        self.draft_settings.normalize(&self.bundle.app);
        let theme_changed = self.bundle.user_settings.theme != self.draft_settings.theme;
        self.bundle.user_settings = self.draft_settings.clone();
        if theme_changed {
            self.theme_dirty = true;
        }
        self.clear_resolved_feedback();
        self.persist_settings()
    }

    // Kullanıcı ayarlarını app.toml varsayılanlarına döndürür / Resets user settings to defaults
    pub fn reset_settings_to_defaults(&mut self) -> Result<u64, String> {
        self.draft_settings = UserSettings::from_defaults(&self.bundle.app);
        self.fan_curve = self.draft_settings.fan_curve.clone();
        self.selected_profile = self.draft_settings.saved_thermal_profile;
        let min_level = self.bundle.app.fan_safety.fallback_min_level;
        self.manual_cpu_level = min_level;
        self.manual_gpu_level = min_level;
        self.link_manual_fans = true;
        self.bundle.user_settings = self.draft_settings.clone();
        self.profile_ui = ProfileBarState::default();
        self.theme_dirty = true;
        self.clear_resolved_feedback();
        self.persist_settings()
    }

    fn persist_settings(&mut self) -> Result<u64, String> {
        match self.bundle.save_user_settings() {
            Ok(()) => {
                self.settings_feedback = None;
                Ok(self.bundle.user_settings.refresh_ms)
            }
            Err(err) => {
                let msg = err.to_string();
                self.settings_feedback =
                    Some(err_feedback("settings.save_failed", Some(msg.clone())));
                Err(msg)
            }
        }
    }
}

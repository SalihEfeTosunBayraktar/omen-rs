use crate::service::AutostartService;
use crate::ui::state::{err_feedback, ok_feedback, UiState};

// Uygulama açılışında salt okunur Görev Zamanlayıcı servisini kurar / Initializes Task Scheduler autostart
pub fn init_autostart_service(state: &mut UiState) -> Option<AutostartService> {
    let service = AutostartService::for_task_scheduler(state.bundle.app.autostart.clone()).ok()?;
    state.sync_autostart_from_service(&service);
    Some(service)
}

impl UiState {
    // Kayıt defterindeki gerçek durumu salt okunur olarak ayarlara yansıtır / Read-only startup sync
    pub fn sync_autostart_from_service(&mut self, autostart: &AutostartService) {
        if let Ok(enabled) = autostart.is_enabled() {
            self.bundle.user_settings.autostart_enabled = enabled;
            self.draft_settings.autostart_enabled = enabled;
        }
    }

    // Kullanıcı açıkça anahtarı değiştirdiğinde kayıt defterini günceller / Applies explicit toggle
    pub fn set_autostart_enabled(
        &mut self,
        enabled: bool,
        autostart: Option<&AutostartService>,
    ) -> Result<(), String> {
        let Some(service) = autostart else {
            return Err(self.record_autostart_error("autostart service unavailable".to_string()));
        };
        if let Err(err) = service.apply(enabled, self.bundle.user_settings.start_minimized) {
            return Err(self.record_autostart_error(err.to_string()));
        }
        self.bundle.user_settings.autostart_enabled = enabled;
        self.draft_settings.autostart_enabled = enabled;
        let ok_key = if enabled {
            "settings.autostart_enabled_ok"
        } else {
            "settings.autostart_disabled_ok"
        };
        self.persist_autostart_choice(ok_key)
    }

    // Gizli başlatma tercihini kaydeder; otomatik başlatma açıksa kayıt defterini de yeniler / Updates flag
    pub fn set_start_minimized(
        &mut self,
        minimized: bool,
        autostart: Option<&AutostartService>,
    ) -> Result<(), String> {
        if self.bundle.user_settings.autostart_enabled {
            let Some(service) = autostart else {
                return Err(self.record_autostart_error("autostart service unavailable".to_string()));
            };
            if let Err(err) = service.apply(true, minimized) {
                return Err(self.record_autostart_error(err.to_string()));
            }
        }
        self.bundle.user_settings.start_minimized = minimized;
        self.draft_settings.start_minimized = minimized;
        self.persist_autostart_choice("settings.autostart_updated_ok")
    }

    // Ayarları varsayılana döndürürken gerekiyorsa otomatik başlatma kaydını temizler / Resets with registry sync
    pub fn reset_settings_with_autostart(
        &mut self,
        autostart: Option<&AutostartService>,
    ) -> Result<u64, String> {
        let was_enabled = self.bundle.user_settings.autostart_enabled;
        let default_enabled = self.bundle.app.defaults.autostart_enabled;
        let default_minimized = self.bundle.app.defaults.start_minimized;
        if was_enabled != default_enabled {
            let Some(service) = autostart else {
                return Err(self.record_autostart_error("autostart service unavailable".to_string()));
            };
            if let Err(err) = service.apply(default_enabled, default_minimized) {
                return Err(self.record_autostart_error(err.to_string()));
            }
        }
        self.reset_settings_to_defaults()
    }

    fn persist_autostart_choice(&mut self, ok_key: &str) -> Result<(), String> {
        match self.bundle.save_user_settings() {
            Ok(()) => {
                self.settings_feedback = Some(ok_feedback(ok_key));
                Ok(())
            }
            Err(err) => {
                let msg = err.to_string();
                self.settings_feedback = Some(err_feedback("settings.save_failed", Some(msg.clone())));
                Err(msg)
            }
        }
    }

    fn record_autostart_error(&mut self, detail: String) -> String {
        self.settings_feedback = Some(err_feedback("settings.autostart_failed", Some(detail.clone())));
        detail
    }
}

use crate::config::UserSettings;
use crate::model::fan_curve::{FanCurvePresetId, SavedFanProfile};
use crate::model::hardware::SavedFanMode;
use crate::service::curve_evaluator::sanitize_curve;
use crate::service::fan_profile_store::{
    create_profile, delete_profile, find_profile, rename_profile, update_profile_curve,
    ProfileError,
};
use crate::ui::state::{err_feedback, ok_feedback_with_detail, UiState};

// Kayıtlı fan profili çubuğu satır içi form durumu / Inline input state for saved profile bar
#[derive(Debug, Default, Clone)]
pub struct ProfileBarState {
    pub creating: bool,
    pub new_name: String,
    pub renaming_id: Option<String>,
    pub rename_input: String,
}

impl ProfileBarState {
    // Seçili profil için satır içi yeniden adlandırmayı başlatır / Starts inline rename editing
    pub fn start_rename(&mut self, id: &str, current_name: &str) {
        self.renaming_id = Some(id.to_string());
        self.rename_input = current_name.to_string();
    }

    // Satır içi yeniden adlandırma düzenleyicisini kapatır / Cancels active inline rename
    pub fn cancel_rename(&mut self) {
        self.renaming_id = None;
        self.rename_input.clear();
    }
}

impl UiState {
    pub fn saved_fan_profiles(&self) -> &[SavedFanProfile] {
        &self.bundle.user_settings.saved_fan_profiles
    }

    pub fn active_fan_profile(&self) -> Option<&SavedFanProfile> {
        let id = self.bundle.user_settings.active_fan_profile_id.as_deref()?;
        find_profile(&self.bundle.user_settings.saved_fan_profiles, id)
    }

    // Yerleşik fan eğrisi ön ayarını seçer; özel profil seçimini temizler / Selects built-in preset
    pub fn select_curve_preset(&mut self, preset: FanCurvePresetId) {
        self.fan_curve.preset = preset;
        if preset != FanCurvePresetId::Custom {
            self.fan_curve.points = self.bundle.app.fan_curve.preset_points(preset).to_vec();
            self.bundle.user_settings.active_fan_profile_id = None;
            self.draft_settings.active_fan_profile_id = None;
            self.profile_ui.cancel_rename();
        }
    }

    // Eğri düzenlemesini hemen diske ve etkin özel profile atomik kaydeder / Auto-saves curve & active profile
    pub fn auto_save_fan_curve(&mut self, mark_curve_mode: bool) -> Result<(), String> {
        let clean = sanitize_curve(&self.fan_curve, &self.bundle.app.fan_curve);
        let prev = self.bundle.user_settings.clone();
        let prev_curve = self.fan_curve.clone();
        self.fan_curve = clean.clone();
        self.bundle.user_settings.fan_curve = clean.clone();
        if mark_curve_mode {
            self.bundle.user_settings.saved_fan_mode = SavedFanMode::Curve;
        }
        let updated_profile_name = self.sync_active_profile_curve(&clean);
        let (ok_key, detail) = match updated_profile_name {
            Some(name) => ("profile.feedback_updated", Some(name)),
            None => ("feedback.fan_curve_saved", None),
        };
        if let Err(err) = self.persist_profile_change(
            prev, ok_key, detail, "feedback.fan_curve_save_failed",
        ) {
            self.fan_curve = prev_curve;
            return Err(err);
        }
        Ok(())
    }

    fn sync_active_profile_curve(
        &mut self,
        clean: &crate::model::fan_curve::FanCurveConfig,
    ) -> Option<String> {
        let active_id = self.bundle.user_settings.active_fan_profile_id.clone()?;
        update_profile_curve(
            &mut self.bundle.user_settings.saved_fan_profiles,
            &active_id,
            clean,
            &self.bundle.app.fan_curve,
        )
        .ok()?;
        find_profile(&self.bundle.user_settings.saved_fan_profiles, &active_id)
            .map(|p| p.name.clone())
    }

    // Geçerli eğriden yeni adlandırılmış özel profil oluşturur ve kaydeder / Creates and persists profile
    pub fn create_fan_profile(&mut self, name: &str) -> Result<SavedFanProfile, String> {
        let prev = self.bundle.user_settings.clone();
        let created = match create_profile(
            &mut self.bundle.user_settings.saved_fan_profiles,
            name,
            &self.fan_curve,
            &self.bundle.app.fan_curve,
        ) {
            Ok(profile) => profile,
            Err(err) => return Err(self.record_profile_error(&err)),
        };
        let prev_curve = self.fan_curve.clone();
        self.fan_curve = created.curve.clone();
        self.bundle.user_settings.fan_curve = created.curve.clone();
        self.bundle.user_settings.active_fan_profile_id = Some(created.id.clone());
        if let Err(err) = self.persist_profile_change(
            prev,
            "profile.feedback_created",
            Some(created.name.clone()),
            "profile.err_save_failed",
        ) {
            self.fan_curve = prev_curve;
            return Err(err);
        }
        self.profile_ui.creating = false;
        self.profile_ui.new_name.clear();
        self.profile_ui.cancel_rename();
        Ok(created)
    }

    // Kayıtlı özel profili editöre yükler ve etkin profil olarak kaydeder / Loads saved profile
    pub fn select_fan_profile(&mut self, id: &str) -> Result<SavedFanProfile, String> {
        let Some(found) = find_profile(&self.bundle.user_settings.saved_fan_profiles, id).cloned()
        else {
            return Err(self.record_profile_error(&ProfileError::NotFound));
        };
        let clean = sanitize_curve(&found.curve, &self.bundle.app.fan_curve);
        let prev = self.bundle.user_settings.clone();
        let prev_curve = self.fan_curve.clone();
        self.fan_curve = clean.clone();
        self.bundle.user_settings.fan_curve = clean;
        self.bundle.user_settings.active_fan_profile_id = Some(found.id.clone());
        if let Err(err) = self.persist_profile_change(
            prev,
            "profile.feedback_loaded",
            Some(found.name.clone()),
            "profile.err_save_failed",
        ) {
            self.fan_curve = prev_curve;
            return Err(err);
        }
        self.profile_ui.cancel_rename();
        Ok(found)
    }

    // Özel profilin adını doğrular, günceller ve diske yazar / Validates, renames, and persists profile
    pub fn rename_fan_profile(&mut self, id: &str, new_name: &str) -> Result<(), String> {
        let prev = self.bundle.user_settings.clone();
        let max_len = self.bundle.app.fan_curve.max_profile_name_len;
        if let Err(err) = rename_profile(
            &mut self.bundle.user_settings.saved_fan_profiles,
            id,
            new_name,
            max_len,
        ) {
            return Err(self.record_profile_error(&err));
        }
        let clean_name = new_name.trim().to_string();
        self.persist_profile_change(
            prev,
            "profile.feedback_renamed",
            Some(clean_name),
            "profile.err_save_failed",
        )?;
        self.profile_ui.cancel_rename();
        Ok(())
    }

    // Seçili özel profili siler ve değişikliği diske kaydeder / Deletes named profile and persists
    pub fn delete_fan_profile(&mut self, id: &str) -> Result<(), String> {
        let Some(deleted_name) = find_profile(&self.bundle.user_settings.saved_fan_profiles, id)
            .map(|p| p.name.clone())
        else {
            return Err(self.record_profile_error(&ProfileError::NotFound));
        };
        let prev = self.bundle.user_settings.clone();
        if let Err(err) = delete_profile(&mut self.bundle.user_settings.saved_fan_profiles, id) {
            return Err(self.record_profile_error(&err));
        }
        if self.bundle.user_settings.active_fan_profile_id.as_deref() == Some(id) {
            self.bundle.user_settings.active_fan_profile_id = None;
        }
        self.persist_profile_change(
            prev,
            "profile.feedback_deleted",
            Some(deleted_name),
            "profile.err_save_failed",
        )?;
        if self.profile_ui.renaming_id.as_deref() == Some(id) {
            self.profile_ui.cancel_rename();
        }
        Ok(())
    }

    // Ayarlar sekmesinden kaydetme sırasında özel profilleri ve kayıtlı modu korur / Syncs to draft
    pub(crate) fn sync_profiles_to_draft(&mut self) {
        self.draft_settings.fan_curve = self.fan_curve.clone();
        self.draft_settings.saved_fan_profiles = self.bundle.user_settings.saved_fan_profiles.clone();
        self.draft_settings.active_fan_profile_id =
            self.bundle.user_settings.active_fan_profile_id.clone();
        self.draft_settings.saved_thermal_profile = self.bundle.user_settings.saved_thermal_profile;
        self.draft_settings.saved_fan_mode = self.bundle.user_settings.saved_fan_mode;
        self.draft_settings.auto_apply_on_startup = self.bundle.user_settings.auto_apply_on_startup;
    }

    fn persist_profile_change(
        &mut self,
        prev_settings: UserSettings,
        ok_key: &str,
        detail: Option<String>,
        err_key: &str,
    ) -> Result<(), String> {
        match self.bundle.save_user_settings() {
            Ok(()) => {
                self.sync_profiles_to_draft();
                self.feedback = Some(ok_feedback_with_detail(ok_key, detail));
                Ok(())
            }
            Err(err) => {
                self.bundle.user_settings = prev_settings;
                let msg = err.to_string();
                self.feedback = Some(err_feedback(err_key, Some(msg.clone())));
                Err(msg)
            }
        }
    }

    fn record_profile_error(&mut self, err: &ProfileError) -> String {
        self.feedback = Some(err_feedback(err.i18n_key(), err.detail()));
        err.to_string()
    }
}

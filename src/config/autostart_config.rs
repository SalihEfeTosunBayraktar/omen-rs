use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

// Windows oturum açılışı ve açılış koruması yapılandırması / Windows autostart and boot-safe config
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct AutostartConfig {
    pub registry_run_subkey: String,
    pub value_name: String,
    pub minimized_arg: String,
    pub task_name: String,
    pub boot_task_name: String,
    pub boot_safe_arg: String,
    pub schtasks_exe: String,
}

impl AutostartConfig {
    // Kayıt defteri ve Görev Zamanlayıcı alanlarını doğrular / Validates autostart config fields
    pub fn validate(&self) -> Result<(), ConfigError> {
        let fields = [
            ("autostart.registry_run_subkey", &self.registry_run_subkey),
            ("autostart.value_name", &self.value_name),
            ("autostart.minimized_arg", &self.minimized_arg),
            ("autostart.task_name", &self.task_name),
            ("autostart.boot_task_name", &self.boot_task_name),
            ("autostart.boot_safe_arg", &self.boot_safe_arg),
            ("autostart.schtasks_exe", &self.schtasks_exe),
        ];
        for (name, value) in fields {
            if value.trim().is_empty() || value.contains('\0') {
                return Err(ConfigError::Validation(format!(
                    "{name} must be non-empty and must not contain NUL bytes"
                )));
            }
        }
        Ok(())
    }
}

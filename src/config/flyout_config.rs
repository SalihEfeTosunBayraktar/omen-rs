use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

const DEFAULT_DISMISS_GRACE_MS: u64 = 250;
const DEFAULT_UNFOCUSED_TIMEOUT_MS: u64 = 650;
const DEFAULT_REOPEN_DEBOUNCE_MS: u64 = 260;

fn default_dismiss_grace_ms() -> u64 {
    DEFAULT_DISMISS_GRACE_MS
}

fn default_unfocused_timeout_ms() -> u64 {
    DEFAULT_UNFOCUSED_TIMEOUT_MS
}

fn default_reopen_debounce_ms() -> u64 {
    DEFAULT_REOPEN_DEBOUNCE_MS
}

// Tepsi açılır penceresi otomatik gizleme zamanlama ayarları / Tray flyout auto-hide timing config
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct FlyoutConfig {
    #[serde(default = "default_dismiss_grace_ms")]
    pub dismiss_grace_ms: u64,
    #[serde(default = "default_unfocused_timeout_ms")]
    pub unfocused_timeout_ms: u64,
    #[serde(default = "default_reopen_debounce_ms")]
    pub reopen_debounce_ms: u64,
}

impl Default for FlyoutConfig {
    fn default() -> Self {
        Self {
            dismiss_grace_ms: DEFAULT_DISMISS_GRACE_MS,
            unfocused_timeout_ms: DEFAULT_UNFOCUSED_TIMEOUT_MS,
            reopen_debounce_ms: DEFAULT_REOPEN_DEBOUNCE_MS,
        }
    }
}

impl FlyoutConfig {
    // Açılır pencere zamanlama sınırlarını doğrular / Validates flyout auto-hide and debounce bounds
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.dismiss_grace_ms == 0
            || self.unfocused_timeout_ms == 0
            || self.reopen_debounce_ms == 0
        {
            return Err(ConfigError::Validation(
                "flyout timing values must be positive".into(),
            ));
        }
        if self.unfocused_timeout_ms < self.dismiss_grace_ms {
            return Err(ConfigError::Validation(
                "flyout.unfocused_timeout_ms must be >= flyout.dismiss_grace_ms".into(),
            ));
        }
        Ok(())
    }
}

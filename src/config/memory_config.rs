use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

const DEFAULT_RESTORE_REDRAW_FRAMES: u8 = 4;

fn default_restore_redraw_frames() -> u8 {
    DEFAULT_RESTORE_REDRAW_FRAMES
}

// Çalışma kümesi bellek kırpma yapılandırması / Working-set memory trimming configuration
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct MemoryConfig {
    pub trim_on_startup_secs: u64,
    pub trim_on_hide: bool,
    pub hidden_trim_interval_secs: u64,
    #[serde(default = "default_restore_redraw_frames")]
    pub restore_redraw_frames: u8,
}

impl MemoryConfig {
    // Bellek kırpma ve yeniden çizim aralıklarını doğrular / Validates memory trim and redraw bounds
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.trim_on_hide && self.hidden_trim_interval_secs == 0 {
            return Err(ConfigError::Validation(
                "memory.hidden_trim_interval_secs must be positive when trim_on_hide is true".into(),
            ));
        }
        if self.restore_redraw_frames == 0 {
            return Err(ConfigError::Validation(
                "memory.restore_redraw_frames must be positive".into(),
            ));
        }
        Ok(())
    }
}

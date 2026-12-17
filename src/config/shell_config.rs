use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

// Tray, flyout window and worker lifecycle tunables (twinkle-rs `[shell]` equivalent)
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ShellConfig {
    // A tray click right after a focus-loss hide must not reopen the flyout
    pub toggle_guard_ms: u64,
    // Exponential backoff for tray icon registration while Explorer is not ready (logon)
    pub tray_retry_initial_ms: u64,
    pub tray_retry_max_ms: u64,
    // Bounded wait for the worker's BIOS Auto hand-back on exit / logoff
    pub worker_join_timeout_ms: u64,
    // Consecutive Direct2D target recreations before giving up on a frame
    pub paint_retry_max: u32,
    // Release the working set whenever the flyout hides
    pub trim_on_hide: bool,
    // --screenshot renders at this pixel scale after this many live snapshots arrived
    pub screenshot_scale: f32,
    pub screenshot_snapshots: u32,
}

impl ShellConfig {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.tray_retry_initial_ms == 0
            || self.tray_retry_max_ms < self.tray_retry_initial_ms
            || self.worker_join_timeout_ms == 0
        {
            return Err(ConfigError::Validation(
                "shell retry and join timeouts must be positive and ordered".into(),
            ));
        }
        Ok(())
    }
}

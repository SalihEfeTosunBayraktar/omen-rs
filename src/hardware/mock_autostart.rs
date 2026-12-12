use std::sync::{Arc, Mutex};

use crate::hardware::autostart::AutostartStore;
use crate::model::error::HardwareError;

#[derive(Debug, Default)]
struct MockAutostartInner {
    command_line: Option<String>,
    fail_on_read: Option<HardwareError>,
    fail_on_write: Option<HardwareError>,
    fail_on_delete: Option<HardwareError>,
    read_count: usize,
    write_count: usize,
    delete_count: usize,
}

// Testlerde gerçek Windows kayıt defterine dokunmayan bellek içi depo / In-memory autostart store
#[derive(Debug, Clone, Default)]
pub struct MockAutostartStore {
    inner: Arc<Mutex<MockAutostartInner>>,
}

impl MockAutostartStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_initial_command(command_line: impl Into<String>) -> Self {
        let store = Self::new();
        if let Ok(mut guard) = store.inner.lock() {
            guard.command_line = Some(command_line.into());
        }
        store
    }

    pub fn set_read_error(&self, err: Option<HardwareError>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.fail_on_read = err;
        }
    }

    pub fn set_write_error(&self, err: Option<HardwareError>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.fail_on_write = err;
        }
    }

    pub fn set_delete_error(&self, err: Option<HardwareError>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.fail_on_delete = err;
        }
    }

    pub fn stored_command(&self) -> Option<String> {
        self.inner.lock().ok().and_then(|g| g.command_line.clone())
    }

    pub fn read_count(&self) -> usize {
        self.inner.lock().map(|g| g.read_count).unwrap_or(0)
    }

    pub fn write_count(&self) -> usize {
        self.inner.lock().map(|g| g.write_count).unwrap_or(0)
    }

    pub fn delete_count(&self) -> usize {
        self.inner.lock().map(|g| g.delete_count).unwrap_or(0)
    }
}

impl AutostartStore for MockAutostartStore {
    fn is_enabled(&self) -> Result<bool, HardwareError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| HardwareError::Transport("mock autostart mutex poisoned".into()))?;
        guard.read_count += 1;
        if let Some(err) = guard.fail_on_read.clone() {
            return Err(err);
        }
        Ok(guard.command_line.as_ref().is_some_and(|c| !c.trim().is_empty()))
    }

    fn set_enabled(&self, command_line: &str) -> Result<(), HardwareError> {
        if command_line.trim().is_empty() || command_line.contains('\0') {
            return Err(HardwareError::InvalidPayload("autostart command cannot be empty".into()));
        }
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| HardwareError::Transport("mock autostart mutex poisoned".into()))?;
        guard.write_count += 1;
        if let Some(err) = guard.fail_on_write.clone() {
            return Err(err);
        }
        guard.command_line = Some(command_line.to_string());
        Ok(())
    }

    fn set_disabled(&self) -> Result<(), HardwareError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| HardwareError::Transport("mock autostart mutex poisoned".into()))?;
        guard.delete_count += 1;
        if let Some(err) = guard.fail_on_delete.clone() {
            return Err(err);
        }
        guard.command_line = None;
        Ok(())
    }
}

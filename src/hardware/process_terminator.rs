use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::model::error::HardwareError;
use crate::model::telemetry::CoexistenceProcess;

// OGH süreçlerini güvenli biçimde sonlandıran soyutlama / Process termination trait for DI and tests
pub trait ProcessTerminator: Send {
    // Verilen PID'i sonlandırır; erişim engeli veya hata durumunda anlamlı hata döner / Terminates PID
    fn terminate_pid(&self, pid: u32) -> Result<(), HardwareError>;
}

// Win32 OpenProcess + TerminateProcess ile süreci en düşük yetkiyle sonlandırır / Win32 terminator
#[derive(Debug, Default, Clone, Copy)]
pub struct Win32ProcessTerminator;

impl Win32ProcessTerminator {
    pub fn new() -> Self {
        Self
    }
}

impl ProcessTerminator for Win32ProcessTerminator {
    fn terminate_pid(&self, pid: u32) -> Result<(), HardwareError> {
        terminate_pid_os(pid)
    }
}

#[cfg(windows)]
const TERMINATED_EXIT_CODE: u32 = 1;
#[cfg(windows)]
const EXIT_WAIT_TIMEOUT_MS: u32 = 300;

#[cfg(windows)]
fn terminate_pid_os(pid: u32) -> Result<(), HardwareError> {
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};

    if pid == 0 || pid == std::process::id() {
        return Err(HardwareError::InvalidPayload(
            "refusing to terminate protected pid".into(),
        ));
    }
    let Some((handle, can_wait)) = open_process_for_termination(pid)? else {
        // Süreç zaten kapanmışsa başarı kabul edilir / Already-exited process succeeds cleanly
        return Ok(());
    };
    match unsafe { TerminateProcess(handle.0, TERMINATED_EXIT_CODE) } {
        Ok(()) => {
            if can_wait {
                // .NET/UWP süreçlerinin yeniden taramadan önce kapanmasını bekler / Brief exit wait
                let _ = unsafe { WaitForSingleObject(handle.0, EXIT_WAIT_TIMEOUT_MS) };
            }
            Ok(())
        }
        Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            Err(HardwareError::AccessDenied(format!("PID {pid}")))
        }
        Err(err) => Err(HardwareError::Transport(err.to_string())),
    }
}

#[cfg(windows)]
fn open_process_for_termination(pid: u32) -> Result<Option<(OwnedProcessHandle, bool)>, HardwareError> {
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    match unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) } {
        Ok(h) => Ok(Some((OwnedProcessHandle(h), true))),
        Err(err) if err.code() == ERROR_INVALID_PARAMETER.to_hresult() => Ok(None),
        Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            // SYNCHRONIZE engelliyse yalnız sonlandırma yetkisiyle tekrar dener / Fallback without SYNCHRONIZE
            match unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
                Ok(h) => Ok(Some((OwnedProcessHandle(h), false))),
                Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => Ok(None),
                Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                    Err(HardwareError::AccessDenied(format!("PID {pid}")))
                }
                Err(e) => Err(HardwareError::Transport(e.to_string())),
            }
        }
        Err(err) => Err(HardwareError::Transport(err.to_string())),
    }
}

#[cfg(windows)]
struct OwnedProcessHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for OwnedProcessHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(windows))]
fn terminate_pid_os(_pid: u32) -> Result<(), HardwareError> {
    Err(HardwareError::UnsupportedPlatform(
        "process termination requires Windows".into(),
    ))
}

// Testler için deterministik süreç sonlandırıcı taklidi / Deterministic mock ProcessTerminator
#[derive(Debug, Default, Clone)]
pub struct MockProcessTerminator {
    terminated: Arc<Mutex<Vec<u32>>>,
    errors: Arc<Mutex<HashMap<u32, HardwareError>>>,
    live_processes: Option<Arc<Mutex<Vec<CoexistenceProcess>>>>,
}

impl MockProcessTerminator {
    pub fn new() -> Self {
        Self::default()
    }

    // Canlı sahte süreç listesiyle senkron çalışan mock üretir / Syncs kills with mock process list
    pub fn with_live_processes(live_processes: Arc<Mutex<Vec<CoexistenceProcess>>>) -> Self {
        Self {
            terminated: Arc::new(Mutex::new(Vec::new())),
            errors: Arc::new(Mutex::new(HashMap::new())),
            live_processes: Some(live_processes),
        }
    }

    pub fn set_pid_error(&self, pid: u32, err: HardwareError) {
        if let Ok(mut guard) = self.errors.lock() {
            guard.insert(pid, err);
        }
    }

    pub fn terminated_pids(&self) -> Vec<u32> {
        self.terminated
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

impl ProcessTerminator for MockProcessTerminator {
    fn terminate_pid(&self, pid: u32) -> Result<(), HardwareError> {
        if let Ok(guard) = self.errors.lock() {
            if let Some(err) = guard.get(&pid) {
                return Err(err.clone());
            }
        }
        if let Ok(mut guard) = self.terminated.lock() {
            guard.push(pid);
        }
        if let Some(live) = self.live_processes.as_ref() {
            if let Ok(mut procs) = live.lock() {
                procs.retain(|p| p.pid != pid);
            }
        }
        Ok(())
    }
}

use std::path::Path;

use crate::config::AutostartConfig;
pub use crate::hardware::mock_autostart::MockAutostartStore;
use crate::model::error::HardwareError;

// Enjekte edilebilir oturum açılışı kayıt deposu sözleşmesi / Injectable login autostart store trait
pub trait AutostartStore: Send + Sync {
    fn is_enabled(&self) -> Result<bool, HardwareError>;
    fn set_enabled(&self, command_line: &str) -> Result<(), HardwareError>;
    fn set_disabled(&self) -> Result<(), HardwareError>;
}

// Boşluk içeren yolları güvenle tırnaklayarak komut satırı üretir / Builds quoted Run command line
pub fn build_autostart_command(
    exe_path: &Path,
    start_minimized: bool,
    minimized_arg: &str,
) -> String {
    let raw = exe_path.to_string_lossy();
    let cleaned = raw.trim().trim_matches('"');
    let flag = minimized_arg.trim();
    if start_minimized && !flag.is_empty() {
        format!("\"{cleaned}\" {flag}")
    } else {
        format!("\"{cleaned}\"")
    }
}

// HKCU Run kayıt defteri anahtarı üzerinden otomatik başlatma deposu / Win32 HKCU Run store
#[derive(Debug, Clone)]
pub struct RegistryAutostartStore {
    config: AutostartConfig,
}

impl RegistryAutostartStore {
    pub fn new(config: AutostartConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &AutostartConfig {
        &self.config
    }
}

#[cfg(windows)]
mod win32_impl {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
        WIN32_ERROR,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SAM_FLAGS, REG_SZ, RRF_RT_REG_SZ,
    };

    use super::{AutostartStore, RegistryAutostartStore};
    use crate::model::error::HardwareError;

    // Boş UTF-16 NUL sonlandırıcı bayt uzunluğu / Byte length of an empty NUL-terminated UTF-16 string
    const UTF16_EMPTY_BYTES: u32 = 2;

    // Kayıt defteri tutamacını kapsam çıkışında otomatik kapatan RAII koruyucu / RAII HKEY guard
    struct RegKeyGuard(HKEY);

    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = RegCloseKey(self.0);
                }
            }
        }
    }

    fn to_wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn map_win32_error(op: &str, err: WIN32_ERROR) -> HardwareError {
        if err == ERROR_ACCESS_DENIED {
            HardwareError::AccessDenied(format!("{op} failed (Win32 error {})", err.0))
        } else {
            HardwareError::Transport(format!("{op} failed (Win32 error {})", err.0))
        }
    }

    fn open_hkcu_subkey(subkey: &str, access: REG_SAM_FLAGS) -> Result<Option<RegKeyGuard>, HardwareError> {
        let subkey_w = to_wide(subkey);
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                0,
                access,
                &mut hkey,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(Some(RegKeyGuard(hkey)))
        } else if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
            Ok(None)
        } else {
            Err(map_win32_error("RegOpenKeyExW", status))
        }
    }

    impl AutostartStore for RegistryAutostartStore {
        fn is_enabled(&self) -> Result<bool, HardwareError> {
            let Some(guard) = open_hkcu_subkey(&self.config.registry_run_subkey, KEY_QUERY_VALUE)?
            else {
                return Ok(false);
            };
            let value_w = to_wide(&self.config.value_name);
            let mut byte_len: u32 = 0;
            let status = unsafe {
                RegGetValueW(
                    guard.0,
                    PCWSTR::null(),
                    PCWSTR(value_w.as_ptr()),
                    RRF_RT_REG_SZ,
                    None,
                    None,
                    Some(&mut byte_len),
                )
            };
            if status == ERROR_FILE_NOT_FOUND {
                Ok(false)
            } else if status == ERROR_SUCCESS {
                Ok(byte_len > UTF16_EMPTY_BYTES)
            } else {
                Err(map_win32_error("RegGetValueW", status))
            }
        }

        fn set_enabled(&self, command_line: &str) -> Result<(), HardwareError> {
            if command_line.trim().is_empty() || command_line.contains('\0') {
                return Err(HardwareError::InvalidPayload(
                    "autostart command line must be non-empty without NUL bytes".into(),
                ));
            }
            let guard = open_hkcu_subkey(&self.config.registry_run_subkey, KEY_SET_VALUE)?
                .ok_or_else(|| {
                    HardwareError::Transport(format!(
                        "registry subkey not found: {}",
                        self.config.registry_run_subkey
                    ))
                })?;
            let value_w = to_wide(&self.config.value_name);
            let data_bytes: Vec<u8> = to_wide(command_line)
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect();
            let status = unsafe {
                RegSetValueExW(
                    guard.0,
                    PCWSTR(value_w.as_ptr()),
                    0,
                    REG_SZ,
                    Some(&data_bytes),
                )
            };
            if status == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(map_win32_error("RegSetValueExW", status))
            }
        }

        fn set_disabled(&self) -> Result<(), HardwareError> {
            let Some(guard) = open_hkcu_subkey(&self.config.registry_run_subkey, KEY_SET_VALUE)?
            else {
                return Ok(());
            };
            let value_w = to_wide(&self.config.value_name);
            let status = unsafe { RegDeleteValueW(guard.0, PCWSTR(value_w.as_ptr())) };
            if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(map_win32_error("RegDeleteValueW", status))
            }
        }
    }
}

#[cfg(not(windows))]
impl AutostartStore for RegistryAutostartStore {
    fn is_enabled(&self) -> Result<bool, HardwareError> {
        Err(HardwareError::UnsupportedPlatform("autostart registry is Windows-only".into()))
    }

    fn set_enabled(&self, _command_line: &str) -> Result<(), HardwareError> {
        Err(HardwareError::UnsupportedPlatform("autostart registry is Windows-only".into()))
    }

    fn set_disabled(&self) -> Result<(), HardwareError> {
        Err(HardwareError::UnsupportedPlatform("autostart registry is Windows-only".into()))
    }
}

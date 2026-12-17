use std::ffi::c_void;
use std::mem::size_of;

use windows::core::{Error as WinError, BSTR, HSTRING, PCWSTR, VARIANT};
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, RPC_E_CHANGED_MODE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_E_ACCESS_DENIED,
};

use crate::model::error::HardwareError;

// COM oturumunu güvenli kapatmak için RAII koruyucu / RAII guard for COM initialization
pub struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    // Mevcut iş parçacığında COM başlatır / Initializes COM on the current thread
    pub fn init() -> Result<Self, HardwareError> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            return Ok(Self {
                should_uninit: true,
            });
        }
        if hr == RPC_E_CHANGED_MODE {
            return Ok(Self {
                should_uninit: false,
            });
        }
        Err(map_win_error(WinError::from_hresult(hr), "CoInitializeEx"))
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

// Windows hata kodlarını yapısal HardwareError'a eşler / Maps Windows HRESULT errors
pub fn map_win_error(err: WinError, context: &str) -> HardwareError {
    let code = err.code();
    if code == E_ACCESSDENIED || code.0 == WBEM_E_ACCESS_DENIED.0 {
        HardwareError::AccessDenied(format!("{context}: {err}"))
    } else {
        HardwareError::Transport(format!("{context}: {err}"))
    }
}

// Belirtilen WMI ad alanına bağlanır / Connects to target WMI namespace with impersonation
pub fn connect_wmi_namespace(namespace: &str) -> Result<IWbemServices, HardwareError> {
    let locator: IWbemLocator = unsafe {
        CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| map_win_error(e, "CoCreateInstance(WbemLocator)"))?
    };
    let services = unsafe {
        locator
            .ConnectServer(
                &BSTR::from(namespace),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(|e| map_win_error(e, "ConnectServer"))?
    };
    unsafe {
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| map_win_error(e, "CoSetProxyBlanket"))?;
    }
    Ok(services)
}

// Mevcut sürecin yönetici (elevated) olup olmadığını denetler / Checks Windows token elevation
pub fn is_process_elevated() -> bool {
    let mut token = HANDLE::default();
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut out_len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast::<c_void>()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut out_len,
        )
    };
    let _ = unsafe { CloseHandle(token) };
    ok.is_ok() && elevation.TokenIsElevated != 0
}

// WMI nesne özelliğini yazar / Sets a named property on IWbemClassObject
pub fn put_property(
    obj: &IWbemClassObject,
    name: &str,
    val: &VARIANT,
) -> Result<(), HardwareError> {
    let wide = HSTRING::from(name);
    unsafe { obj.Put(PCWSTR(wide.as_ptr()), 0, val, 0) }
        .map_err(|e| map_win_error(e, name))
}

// WMI nesne özelliğini okur / Reads a named property from IWbemClassObject
pub fn get_property(obj: &IWbemClassObject, name: &str) -> Result<VARIANT, HardwareError> {
    let wide = HSTRING::from(name);
    let mut val = VARIANT::default();
    unsafe { obj.Get(PCWSTR(wide.as_ptr()), 0, &mut val, None, None) }
        .map_err(|e| map_win_error(e, name))?;
    Ok(val)
}

use std::ffi::c_void;
use std::slice;

use windows::core::{imp, Interface, BSTR, IUnknown, VARIANT};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayCreateVector, SafeArrayDestroy, SafeArrayGetLBound,
    SafeArrayGetUBound, SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::{VT_ARRAY, VT_UI1};
use windows::Win32::System::Wmi::IWbemClassObject;

use crate::hardware::wmi_com::map_win_error;
use crate::model::error::HardwareError;

// Bayt dilimini SAFEARRAY(VT_UI1) VARIANT nesnesine çevirir / Packs bytes into SAFEARRAY(VT_UI1)
pub fn bytes_to_variant(bytes: &[u8]) -> Result<VARIANT, HardwareError> {
    let count = u32::try_from(bytes.len())
        .map_err(|_| HardwareError::InvalidPayload("payload exceeds u32 length".into()))?;
    let psa = unsafe { SafeArrayCreateVector(VT_UI1, 0, count) };
    if psa.is_null() {
        return Err(HardwareError::Transport("SafeArrayCreateVector failed".into()));
    }
    if !bytes.is_empty() {
        if let Err(err) = copy_bytes_into_safearray(psa, bytes) {
            unsafe {
                let _ = SafeArrayDestroy(psa);
            }
            return Err(err);
        }
    }
    Ok(wrap_safearray_variant(psa))
}

fn copy_bytes_into_safearray(psa: *mut SAFEARRAY, bytes: &[u8]) -> Result<(), HardwareError> {
    let mut data_ptr: *mut c_void = std::ptr::null_mut();
    unsafe {
        SafeArrayAccessData(psa, &mut data_ptr)
            .map_err(|e| map_win_error(e, "SafeArrayAccessData"))?;
        if data_ptr.is_null() {
            let _ = SafeArrayUnaccessData(psa);
            return Err(HardwareError::Transport(
                "SafeArrayAccessData returned null pointer".into(),
            ));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data_ptr.cast::<u8>(), bytes.len());
        SafeArrayUnaccessData(psa).map_err(|e| map_win_error(e, "SafeArrayUnaccessData"))?;
    }
    Ok(())
}

fn wrap_safearray_variant(psa: *mut SAFEARRAY) -> VARIANT {
    let raw = imp::VARIANT {
        Anonymous: imp::VARIANT_0 {
            Anonymous: imp::VARIANT_0_0 {
                vt: VT_ARRAY.0 | VT_UI1.0,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: imp::VARIANT_0_0_0 {
                    parray: psa.cast::<imp::SAFEARRAY>(),
                },
            },
        },
    };
    unsafe { VARIANT::from_raw(raw) }
}

// WMI UInt32 alanı için VARIANT üretir / Wraps u32 into WMI-compatible VARIANT
pub fn u32_to_variant(value: u32) -> VARIANT {
    VARIANT::from(value as i32)
}

// Gömülü IWbemClassObject nesnesini VT_UNKNOWN olarak sarar / Wraps embedded WMI object
pub fn object_to_variant(obj: &IWbemClassObject) -> Result<VARIANT, HardwareError> {
    let unknown: IUnknown = obj
        .cast::<IUnknown>()
        .map_err(|e| map_win_error(e, "object_to_variant"))?;
    Ok(VARIANT::from(unknown))
}

// SAFEARRAY(VT_UI1) içeren VARIANT'tan bayt vektörü çıkarır / Extracts byte Vec from VARIANT
pub fn variant_to_bytes(var: &VARIANT) -> Result<Vec<u8>, HardwareError> {
    let raw = var.as_raw();
    let vt = unsafe { raw.Anonymous.Anonymous.vt };
    let expected = VT_ARRAY.0 | VT_UI1.0;
    if vt != expected {
        return Err(HardwareError::InvalidPayload(format!("unexpected vt {vt}")));
    }
    let psa = unsafe { raw.Anonymous.Anonymous.Anonymous.parray }.cast::<SAFEARRAY>();
    if psa.is_null() {
        return Ok(Vec::new());
    }
    let len = read_safearray_len(psa)?;
    if len == 0 {
        return Ok(Vec::new());
    }
    copy_bytes_from_safearray(psa, len)
}

fn read_safearray_len(psa: *mut SAFEARRAY) -> Result<usize, HardwareError> {
    let lbound = unsafe { SafeArrayGetLBound(psa, 1) }
        .map_err(|e| map_win_error(e, "SafeArrayGetLBound"))?;
    let ubound = unsafe { SafeArrayGetUBound(psa, 1) }
        .map_err(|e| map_win_error(e, "SafeArrayGetUBound"))?;
    let len_i64 = i64::from(ubound)
        .checked_sub(i64::from(lbound))
        .and_then(|d| d.checked_add(1))
        .ok_or_else(|| HardwareError::InvalidPayload("safearray bounds overflow".into()))?;
    if len_i64 <= 0 {
        return Ok(0);
    }
    usize::try_from(len_i64)
        .map_err(|_| HardwareError::InvalidPayload("safearray length overflow".into()))
}

fn copy_bytes_from_safearray(psa: *mut SAFEARRAY, len: usize) -> Result<Vec<u8>, HardwareError> {
    let mut data_ptr: *mut c_void = std::ptr::null_mut();
    unsafe {
        SafeArrayAccessData(psa, &mut data_ptr)
            .map_err(|e| map_win_error(e, "SafeArrayAccessData"))?;
        if data_ptr.is_null() {
            let _ = SafeArrayUnaccessData(psa);
            return Err(HardwareError::Transport(
                "SafeArrayAccessData returned null pointer".into(),
            ));
        }
        let out = slice::from_raw_parts(data_ptr.cast::<u8>(), len).to_vec();
        SafeArrayUnaccessData(psa).map_err(|e| map_win_error(e, "SafeArrayUnaccessData"))?;
        Ok(out)
    }
}

// Sayısal VARIANT değerini u32 olarak okur / Extracts u32 from numeric VARIANT
pub fn variant_to_u32(var: &VARIANT) -> Result<u32, HardwareError> {
    if let Ok(val) = u32::try_from(var) {
        return Ok(val);
    }
    if let Ok(val) = i32::try_from(var) {
        return Ok(val as u32);
    }
    Err(HardwareError::InvalidPayload(format!(
        "expected integer variant, got {var:?}"
    )))
}

// Metin VARIANT değerini String olarak okur / Extracts String from BSTR VARIANT
pub fn variant_to_string(var: &VARIANT) -> Result<String, HardwareError> {
    BSTR::try_from(var)
        .map(|s| s.to_string())
        .map_err(|e| map_win_error(e, "variant_to_string"))
}

// Gömülü WMI nesnesini VARIANT'tan çıkarır / Extracts embedded IWbemClassObject from VARIANT
pub fn variant_to_object(var: &VARIANT) -> Result<IWbemClassObject, HardwareError> {
    let unk = IUnknown::try_from(var).map_err(|e| map_win_error(e, "variant_to_object"))?;
    unk.cast::<IWbemClassObject>()
        .map_err(|e| map_win_error(e, "cast IWbemClassObject"))
}

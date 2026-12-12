use crate::model::telemetry::MemoryTelemetry;

const PERCENT_SCALE: f64 = 100.0;
const MIN_PERCENT: f64 = 0.0;
const MAX_PERCENT: f64 = 100.0;
const WIN11_MIN_BUILD: u32 = 22000;
const WIN10_PREFIX: &str = "Windows 10";
const WIN11_PREFIX: &str = "Windows 11";
const CPU_REG_SUBKEY: &str = "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0";
const CPU_REG_VALUE: &str = "ProcessorNameString";
const OS_REG_SUBKEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
const OS_REG_PRODUCT: &str = "ProductName";
const OS_REG_BUILD: &str = "CurrentBuildNumber";
const OS_REG_DISPLAY: &str = "DisplayVersion";
const HOSTNAME_BUFFER_LEN: usize = 256;
const REG_STRING_BYTES: usize = 512;

// Sistem CPU zaman örneği (100ns birimi) / System CPU time counters in 100ns ticks
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimesSample {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

// İki sistem zaman örneği arasındaki toplam CPU kullanım yüzdesini hesaplar / Computes CPU usage %
pub fn compute_cpu_usage_pct(prev: CpuTimesSample, cur: CpuTimesSample) -> Option<f32> {
    let idle_delta = cur.idle.saturating_sub(prev.idle);
    let kernel_delta = cur.kernel.saturating_sub(prev.kernel);
    let user_delta = cur.user.saturating_sub(prev.user);
    // Windows'ta kernel süresi idle süresini içerir / On Windows, kernel time includes idle time
    let total = kernel_delta.saturating_add(user_delta);
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle_delta);
    let pct = ((busy as f64 / total as f64) * PERCENT_SCALE).clamp(MIN_PERCENT, MAX_PERCENT);
    Some(pct as f32)
}

// Windows 11 yapı numarasına göre kayıt defteri ürün adını düzeltir / Normalizes Windows 11 OS label
pub fn format_windows_os_version(
    product_name: &str,
    build_number: Option<u32>,
    display_version: &str,
) -> String {
    let trimmed = product_name.trim();
    let base = if build_number.is_some_and(|b| b >= WIN11_MIN_BUILD) && trimmed.contains(WIN10_PREFIX)
    {
        trimmed.replacen(WIN10_PREFIX, WIN11_PREFIX, 1)
    } else {
        trimmed.to_string()
    };
    let disp = display_version.trim();
    if base.is_empty() {
        disp.to_string()
    } else if disp.is_empty() || base.contains(disp) {
        base
    } else {
        format!("{base} {disp}")
    }
}

// NUL sonlandırmalı UTF-16 tamponunu kırpılmış metne çevirir / Decodes NUL-terminated UTF-16 buffer
pub fn decode_wide_nul(buf: &[u16]) -> String {
    let len = buf.iter().position(|&ch| ch == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

// 32-bit yüksek ve düşük FILETIME parçalarını 64-bit tam sayıya birleştirir / Combines FILETIME parts
pub fn combine_filetime_u64(high: u32, low: u32) -> u64 {
    ((high as u64) << 32) | (low as u64)
}

#[cfg(windows)]
pub fn read_cpu_times() -> Option<CpuTimesSample> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;

    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some(CpuTimesSample {
        idle: combine_filetime_u64(idle.dwHighDateTime, idle.dwLowDateTime),
        kernel: combine_filetime_u64(kernel.dwHighDateTime, kernel.dwLowDateTime),
        user: combine_filetime_u64(user.dwHighDateTime, user.dwLowDateTime),
    })
}

#[cfg(not(windows))]
pub fn read_cpu_times() -> Option<CpuTimesSample> {
    None
}

#[cfg(windows)]
pub fn read_memory_usage_mb(bytes_per_mb: f64) -> MemoryTelemetry {
    use std::mem::size_of;
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    if bytes_per_mb <= 0.0 {
        return MemoryTelemetry { used_mb: 0.0, total_mb: 0.0 };
    }
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return MemoryTelemetry { used_mb: 0.0, total_mb: 0.0 };
    }
    let total = status.ullTotalPhys;
    let used = total.saturating_sub(status.ullAvailPhys);
    MemoryTelemetry {
        used_mb: (used as f64) / bytes_per_mb,
        total_mb: (total as f64) / bytes_per_mb,
    }
}

#[cfg(not(windows))]
pub fn read_memory_usage_mb(_bytes_per_mb: f64) -> MemoryTelemetry {
    MemoryTelemetry { used_mb: 0.0, total_mb: 0.0 }
}

#[cfg(windows)]
pub fn read_hostname() -> String {
    use windows::core::PWSTR;
    use windows::Win32::System::SystemInformation::{
        ComputerNamePhysicalDnsHostname, GetComputerNameExW,
    };

    let mut buf = [0u16; HOSTNAME_BUFFER_LEN];
    let mut size = buf.len() as u32;
    let res = unsafe {
        GetComputerNameExW(
            ComputerNamePhysicalDnsHostname,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
    };
    if res.is_ok() {
        decode_wide_nul(&buf[..(size as usize).min(buf.len())])
    } else {
        String::new()
    }
}

#[cfg(not(windows))]
pub fn read_hostname() -> String {
    String::new()
}

#[cfg(windows)]
pub fn read_cpu_brand() -> String {
    read_hklm_string(CPU_REG_SUBKEY, CPU_REG_VALUE).unwrap_or_default()
}

#[cfg(not(windows))]
pub fn read_cpu_brand() -> String {
    String::new()
}

#[cfg(windows)]
pub fn read_os_version() -> String {
    let product = read_hklm_string(OS_REG_SUBKEY, OS_REG_PRODUCT).unwrap_or_default();
    let build = read_hklm_string(OS_REG_SUBKEY, OS_REG_BUILD)
        .and_then(|s| s.trim().parse::<u32>().ok());
    let display = read_hklm_string(OS_REG_SUBKEY, OS_REG_DISPLAY).unwrap_or_default();
    format_windows_os_version(&product, build, &display)
}

#[cfg(not(windows))]
pub fn read_os_version() -> String {
    String::new()
}

#[cfg(windows)]
fn read_hklm_string(subkey: &str, value_name: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; REG_STRING_BYTES / 2];
    let mut byte_len = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut byte_len),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let words = ((byte_len as usize) / 2).min(buf.len());
    Some(decode_wide_nul(&buf[..words]))
}

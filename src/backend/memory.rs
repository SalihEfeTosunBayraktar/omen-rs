// Process working-set helpers: measurement for the UI and trimming when the flyout hides

#[cfg(windows)]
pub fn measure_self_ram_mb(bytes_per_mb: f64) -> f64 {
    use std::mem::size_of;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    if bytes_per_mb <= 0.0 {
        return 0.0;
    }
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, cb) };
    if ok.as_bool() {
        (counters.WorkingSetSize as f64) / bytes_per_mb
    } else {
        0.0
    }
}

#[cfg(not(windows))]
pub fn measure_self_ram_mb(_bytes_per_mb: f64) -> f64 {
    0.0
}

// Kullanılmayan soğuk bellek sayfalarını işletim sistemine geri verir / Trims unused working-set pages
#[cfg(windows)]
pub fn trim_working_set() -> bool {
    use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;

    unsafe { K32EmptyWorkingSet(GetCurrentProcess()).as_bool() }
}

#[cfg(not(windows))]
pub fn trim_working_set() -> bool {
    false
}

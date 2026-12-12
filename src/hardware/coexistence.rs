use crate::config::app_config::CoexistenceConfig;
use crate::hardware::bios_trait::CoexistenceDetector;
use crate::model::telemetry::{CoexistenceProcess, CoexistenceStats};

const EXE_SUFFIX: &str = ".exe";

// Çalışan HP OGH süreçlerini yalnız Win32 Toolhelp32 ile salt okunur tarar / Zero-overhead OGH scanner
pub struct ProcessCoexistenceDetector {
    config: CoexistenceConfig,
}

impl ProcessCoexistenceDetector {
    pub fn new(config: CoexistenceConfig) -> Self {
        Self { config }
    }

    // Sürecin aktif çakışan OGH listesinde olup olmadığını denetler / Matches active conflicting list
    pub fn is_conflicting_target(&self, process_name: &str) -> bool {
        matches_list(&self.config.ogh_processes, process_name)
    }

    // Sürecin pasif HP donanım servis listesinde olup olmadığını denetler / Matches passive service list
    pub fn is_passive_target(&self, process_name: &str) -> bool {
        matches_list(&self.config.ogh_passive_processes, process_name)
    }

    // Süreci sınıflandırır: Some(true) çakışan, Some(false) pasif servis / Classifies tracked HP process
    pub fn classify_process(&self, process_name: &str) -> Option<bool> {
        if self.is_conflicting_target(process_name) {
            Some(true)
        } else if self.is_passive_target(process_name) {
            Some(false)
        } else {
            None
        }
    }

    // Süreç adının .exe uzantısından bağımsız izlenen OGH listesinde olduğunu denetler / Suffix-safe match
    pub fn matches_target(&self, process_name: &str) -> bool {
        self.classify_process(process_name).is_some()
    }
}

impl CoexistenceDetector for ProcessCoexistenceDetector {
    fn scan_coexistence(&mut self) -> CoexistenceStats {
        let mut processes = scan_matching_processes(self, self.config.bytes_per_mb);
        processes.sort_by(|a, b| {
            b.is_conflict
                .cmp(&a.is_conflict)
                .then(a.name.cmp(&b.name))
                .then(a.pid.cmp(&b.pid))
        });
        CoexistenceStats::from_processes(processes)
    }
}

fn matches_list(targets: &[String], process_name: &str) -> bool {
    let normalized = strip_exe_suffix(process_name);
    targets
        .iter()
        .any(|target| normalized.eq_ignore_ascii_case(strip_exe_suffix(target)))
}

pub(crate) fn strip_exe_suffix(name: &str) -> &str {
    if name.len() >= EXE_SUFFIX.len()
        && name[name.len() - EXE_SUFFIX.len()..].eq_ignore_ascii_case(EXE_SUFFIX)
    {
        &name[..name.len() - EXE_SUFFIX.len()]
    } else {
        name
    }
}

#[cfg(windows)]
fn scan_matching_processes(
    detector: &ProcessCoexistenceDetector,
    bytes_per_mb: f64,
) -> Vec<CoexistenceProcess> {
    use std::mem::size_of;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let Ok(raw_snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let snapshot = SafeHandle(raw_snap);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_err() {
        return Vec::new();
    }
    let mut matched = Vec::new();
    loop {
        if let Some(proc_info) = inspect_entry(detector, &entry, bytes_per_mb) {
            matched.push(proc_info);
        }
        if unsafe { Process32NextW(snapshot.0, &mut entry) }.is_err() {
            break;
        }
    }
    matched
}

#[cfg(windows)]
fn inspect_entry(
    detector: &ProcessCoexistenceDetector,
    entry: &windows::Win32::System::Diagnostics::ToolHelp::PROCESSENTRY32W,
    bytes_per_mb: f64,
) -> Option<CoexistenceProcess> {
    let name = crate::hardware::win32_sysinfo::decode_wide_nul(&entry.szExeFile);
    let is_conflict = detector.classify_process(&name)?;
    let pid = entry.th32ProcessID;
    let working_set_mb = query_process_working_set_mb(pid, bytes_per_mb);
    Some(CoexistenceProcess {
        pid,
        name,
        working_set_mb,
        is_conflict,
    })
}

// Yalnız eşleşen OGH PID'leri için en düşük yetkili bellek sorgusu açar / Queries RAM for matched PIDs only
#[cfg(windows)]
fn query_process_working_set_mb(pid: u32, bytes_per_mb: f64) -> f64 {
    use std::mem::size_of;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    if bytes_per_mb <= 0.0 {
        return 0.0;
    }
    let Ok(raw_proc) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return 0.0;
    };
    let handle = SafeHandle(raw_proc);
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(handle.0, &mut counters, cb) };
    if ok.as_bool() {
        (counters.WorkingSetSize as f64) / bytes_per_mb
    } else {
        0.0
    }
}

#[cfg(windows)]
struct SafeHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for SafeHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(windows))]
fn scan_matching_processes(
    _detector: &ProcessCoexistenceDetector,
    _bytes_per_mb: f64,
) -> Vec<CoexistenceProcess> {
    Vec::new()
}

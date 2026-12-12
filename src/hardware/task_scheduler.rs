use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::AutostartConfig;
use crate::hardware::autostart::{AutostartStore, RegistryAutostartStore};
pub use crate::hardware::task_scheduler_xml::{
    build_boot_safe_task_xml, build_logon_task_xml, encode_utf16le_with_bom, parse_command_line,
    xml_escape,
};
use crate::model::error::HardwareError;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CP_OEMCP: u32 = 1;
const TEMP_XML_PREFIX: &str = "omen_rs_task";
const TEMP_XML_EXT: &str = "xml";

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn MultiByteToWideChar(
        code_page: u32,
        dw_flags: u32,
        lp_multi_byte_str: *const u8,
        cb_multi_byte: i32,
        lp_wide_char_str: *mut u16,
        cch_wide_char: i32,
    ) -> i32;
}

static TEMP_XML_COUNTER: AtomicU64 = AtomicU64::new(0);

// Görev Zamanlayıcı tabanlı yükseltilmiş otomatik başlatma deposu / Task Scheduler autostart store
#[derive(Debug, Clone)]
pub struct TaskSchedulerAutostartStore {
    config: AutostartConfig,
    legacy_store: RegistryAutostartStore,
}

impl TaskSchedulerAutostartStore {
    pub fn new(config: AutostartConfig) -> Self {
        let legacy_store = RegistryAutostartStore::new(config.clone());
        Self { config, legacy_store }
    }

    pub fn config(&self) -> &AutostartConfig {
        &self.config
    }

    fn run_schtasks(&self, args: &[&str]) -> Result<Output, HardwareError> {
        let mut cmd = Command::new(&self.config.schtasks_exe);
        cmd.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.output().map_err(|err| {
            HardwareError::Transport(format!("failed to invoke {}: {err}", self.config.schtasks_exe))
        })
    }

    fn query_task_exists(&self, task_name: &str) -> Result<bool, HardwareError> {
        let out = self.run_schtasks(&["/Query", "/TN", task_name])?;
        classify_query_output(&out)
    }

    fn delete_task_best_effort(&self, task_name: &str) {
        let _ = self.run_schtasks(&["/Delete", "/TN", task_name, "/F"]);
    }

    fn register_task_xml(&self, task_name: &str, xml: &str) -> Result<(), HardwareError> {
        let tmp = TempXmlFile::create(task_name, xml)?;
        let tmp_str = tmp.path().to_string_lossy().into_owned();
        let out = self.run_schtasks(&["/Create", "/TN", task_name, "/XML", &tmp_str, "/F"])?;
        if out.status.success() {
            Ok(())
        } else {
            Err(map_schtasks_error("schtasks /Create", &out))
        }
    }

    fn delete_task_if_present(&self, task_name: &str) -> Result<(), HardwareError> {
        if !self.query_task_exists(task_name)? {
            return Ok(());
        }
        let out = self.run_schtasks(&["/Delete", "/TN", task_name, "/F"])?;
        if out.status.success() {
            Ok(())
        } else {
            Err(map_schtasks_error("schtasks /Delete", &out))
        }
    }
}

impl AutostartStore for TaskSchedulerAutostartStore {
    fn is_enabled(&self) -> Result<bool, HardwareError> {
        self.query_task_exists(&self.config.task_name)
    }

    fn set_enabled(&self, command_line: &str) -> Result<(), HardwareError> {
        let (exe_path, args) = parse_command_line(command_line)?;
        let working_dir = exe_path.parent().filter(|p| !p.as_os_str().is_empty());
        let logon_xml = build_logon_task_xml(&exe_path, &args, working_dir);
        let boot_xml =
            build_boot_safe_task_xml(&exe_path, &self.config.boot_safe_arg, working_dir);
        self.register_task_xml(&self.config.task_name, &logon_xml)?;
        if let Err(err) = self.register_task_xml(&self.config.boot_task_name, &boot_xml) {
            // İkinci görev başarısız olursa kısmi kaydı temizler / Roll back logon task on partial failure
            self.delete_task_best_effort(&self.config.task_name);
            return Err(err);
        }
        // Çift non-admin başlatmayı önlemek için eski HKCU Run girdisini temizler / Clears legacy HKCU Run
        let _ = self.legacy_store.set_disabled();
        Ok(())
    }

    fn set_disabled(&self) -> Result<(), HardwareError> {
        self.delete_task_if_present(&self.config.task_name)?;
        self.delete_task_if_present(&self.config.boot_task_name)?;
        let _ = self.legacy_store.set_disabled();
        Ok(())
    }
}

// Geçici görev XML dosyasını kapsam çıkışında temizleyen RAII koruyucu / RAII temp XML file guard
struct TempXmlFile(PathBuf);

impl TempXmlFile {
    fn create(tag: &str, contents: &str) -> Result<Self, HardwareError> {
        let seq = TEMP_XML_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let safe_tag: String = tag
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let pid = std::process::id();
        let name = format!("{TEMP_XML_PREFIX}_{safe_tag}_{pid}_{nanos}_{seq}.{TEMP_XML_EXT}");
        let path = std::env::temp_dir().join(name);
        // schtasks.exe /Create /XML UTF-16LE BOM baytları bekler / schtasks requires UTF-16LE BOM bytes
        let payload = encode_utf16le_with_bom(contents);
        fs::write(&path, &payload).map_err(|err| {
            HardwareError::Transport(format!("failed to write temp task XML {}: {err}", path.display()))
        })?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempXmlFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

// Konsol çıktısını UTF-8 veya Windows OEM kod sayfasından çözer / Decodes UTF-8 or Windows OEMCP output
pub fn decode_console_output(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_owned();
    }
    #[cfg(windows)]
    if let Some(decoded) = decode_windows_oem(bytes) {
        return decoded;
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(windows)]
fn decode_windows_oem(bytes: &[u8]) -> Option<String> {
    let in_len = i32::try_from(bytes.len()).ok()?;
    // İki aşamalı Win32 çağrısı: önce gerekli UTF-16 uzunluğunu sorgular / Two-pass Win32 length probe
    let wide_len = unsafe {
        MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), in_len, std::ptr::null_mut(), 0)
    };
    if wide_len <= 0 {
        return None;
    }
    let mut wide = vec![0u16; wide_len as usize];
    let written = unsafe {
        MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), in_len, wide.as_mut_ptr(), wide_len)
    };
    if written <= 0 {
        return None;
    }
    let count = (written as usize).min(wide.len());
    Some(String::from_utf16_lossy(&wide[..count]))
}

// schtasks /Query çıktısında erişim reddini görev yokluğundan ayırır / Separates AccessDenied from not-found
pub fn classify_query_output(out: &Output) -> Result<bool, HardwareError> {
    if out.status.success() {
        return Ok(true);
    }
    let stderr = decode_console_output(&out.stderr);
    let stdout = decode_console_output(&out.stdout);
    if is_access_denied_text(&stderr) || is_access_denied_text(&stdout) {
        return Err(map_schtasks_error("schtasks /Query", out));
    }
    Ok(false)
}

// Çıktıda İngilizce veya Türkçe erişim reddi ifadesini büyük/küçük harf duyarsız arar / Case-insensitive access denied check
pub fn is_access_denied_text(text: &str) -> bool {
    let lower = text.to_lowercase().replace('\u{307}', "");
    lower.contains("access is denied") || lower.contains("erişim engellendi")
}

fn map_schtasks_error(op: &str, out: &Output) -> HardwareError {
    let stderr = decode_console_output(&out.stderr).trim().to_string();
    let stdout = decode_console_output(&out.stdout).trim().to_string();
    let denied = is_access_denied_text(&stderr) || is_access_denied_text(&stdout);
    let detail = if !stderr.is_empty() { stderr } else { stdout };
    if denied {
        HardwareError::AccessDenied(format!("{op} denied: {detail}"))
    } else {
        HardwareError::Transport(format!("{op} failed ({:?}): {detail}", out.status.code()))
    }
}

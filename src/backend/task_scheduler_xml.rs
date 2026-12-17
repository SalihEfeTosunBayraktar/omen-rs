use std::path::{Path, PathBuf};

use crate::model::error::HardwareError;

const SYSTEM_ACCOUNT_SID: &str = "S-1-5-18";
const LOGON_TIME_LIMIT: &str = "PT0S";
const BOOT_SAFE_TIME_LIMIT: &str = "PT2M";
const UTF16LE_BOM: [u8; 2] = [0xFF, 0xFE];

// XML metnini Windows Görev Zamanlayıcı uyumlu UTF-16LE BOM baytlarına çevirir / Encodes XML as UTF-16LE with BOM
pub fn encode_utf16le_with_bom(xml: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(UTF16LE_BOM.len() + xml.len().saturating_mul(2));
    bytes.extend_from_slice(&UTF16LE_BOM);
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

// XML özel karakterlerini güvenli biçimde kaçırır / Escapes XML special characters safely
pub fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

// Yükseltilmiş oturum açılışı Görev Zamanlayıcı XML'i üretir / Builds HIGHEST logon Task Scheduler XML
pub fn build_logon_task_xml(exe_path: &Path, args: &str, working_dir: Option<&Path>) -> String {
    let trigger = "<LogonTrigger><Enabled>true</Enabled></LogonTrigger>";
    let principal = "<LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel>";
    let exec = format_exec_block(exe_path, args, working_dir);
    format_task_xml(
        "Omen-RS elevated logon autostart",
        trigger,
        principal,
        LOGON_TIME_LIMIT,
        false,
        &exec,
    )
}

// Kilit ekranı öncesi SYSTEM açılış koruması XML'i üretir / Builds SYSTEM boot-safe Task Scheduler XML
pub fn build_boot_safe_task_xml(
    exe_path: &Path,
    boot_arg: &str,
    working_dir: Option<&Path>,
) -> String {
    let trigger = "<BootTrigger><Enabled>true</Enabled></BootTrigger>";
    let principal =
        format!("<UserId>{SYSTEM_ACCOUNT_SID}</UserId><RunLevel>HighestAvailable</RunLevel>");
    let exec = format_exec_block(exe_path, boot_arg, working_dir);
    format_task_xml(
        "Omen-RS lock-screen boot-safe BIOS Auto handback",
        trigger,
        &principal,
        BOOT_SAFE_TIME_LIMIT,
        true,
        &exec,
    )
}

// Tırnaklı veya tırnaksız komut satırından exe yolu ve argümanları ayırır / Parses exe and args
pub fn parse_command_line(command_line: &str) -> Result<(PathBuf, String), HardwareError> {
    let trimmed = command_line.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(HardwareError::InvalidPayload(
            "autostart command line must be non-empty without NUL bytes".into(),
        ));
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let Some(end) = rest.find('"') else {
            return Err(HardwareError::InvalidPayload(
                "unterminated quote in autostart command line".into(),
            ));
        };
        let exe = rest[..end].trim();
        if exe.is_empty() {
            return Err(HardwareError::InvalidPayload("empty executable path".into()));
        }
        return Ok((PathBuf::from(exe), rest[end + 1..].trim().to_string()));
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let exe = parts.next().unwrap_or_default().trim();
    let args = parts.next().unwrap_or_default().trim();
    Ok((PathBuf::from(exe), args.to_string()))
}

fn format_exec_block(exe_path: &Path, args: &str, working_dir: Option<&Path>) -> String {
    let escaped_cmd = xml_escape(&exe_path.to_string_lossy());
    let mut block = format!("      <Command>{escaped_cmd}</Command>\n");
    let trimmed_args = args.trim();
    if !trimmed_args.is_empty() {
        let escaped_args = xml_escape(trimmed_args);
        block.push_str(&format!("      <Arguments>{escaped_args}</Arguments>\n"));
    }
    if let Some(dir) = working_dir {
        let raw_dir = dir.to_string_lossy();
        if !raw_dir.trim().is_empty() {
            let escaped_dir = xml_escape(&raw_dir);
            block.push_str(&format!("      <WorkingDirectory>{escaped_dir}</WorkingDirectory>\n"));
        }
    }
    block
}

fn format_task_xml(
    description: &str,
    trigger: &str,
    principal: &str,
    time_limit: &str,
    hidden: bool,
    exec_block: &str,
) -> String {
    let escaped_desc = xml_escape(description);
    // Windows schtasks /Create /XML ve ITaskDefinition yalnızca UTF-16 bildirimini kabul eder / Windows Task Scheduler requires UTF-16 declaration
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
  <RegistrationInfo><Description>{escaped_desc}</Description></RegistrationInfo>\n\
  <Triggers>{trigger}</Triggers>\n\
  <Principals><Principal id=\"Author\">{principal}</Principal></Principals>\n\
  <Settings>\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
    <AllowHardTerminate>true</AllowHardTerminate>\n\
    <StartWhenAvailable>true</StartWhenAvailable>\n\
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\n\
    <AllowStartOnDemand>true</AllowStartOnDemand>\n\
    <Enabled>true</Enabled>\n\
    <Hidden>{hidden}</Hidden>\n\
    <ExecutionTimeLimit>{time_limit}</ExecutionTimeLimit>\n\
  </Settings>\n\
  <Actions Context=\"Author\">\n\
    <Exec>\n\
{exec_block}\
    </Exec>\n\
  </Actions>\n\
</Task>\n"
    )
}

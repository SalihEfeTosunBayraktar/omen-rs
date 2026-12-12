// Donanım ve sistem erişim katmanı / Hardware and repository layer
pub mod autostart;
pub mod bios_trait;
pub mod coexistence;
pub mod memory;
pub mod mock_autostart;
pub mod mock_bios;
pub mod process_terminator;
pub mod task_scheduler;
pub mod task_scheduler_xml;
pub mod telemetry;
pub mod thermal_wmi;
pub mod win32_sysinfo;
pub mod wmi_bios;
pub mod wmi_codec;
#[cfg(windows)]
pub mod wmi_com;
#[cfg(windows)]
pub mod wmi_session;
#[cfg(windows)]
pub mod wmi_variant;

pub use autostart::{
    build_autostart_command, AutostartStore, MockAutostartStore, RegistryAutostartStore,
};
pub use bios_trait::{BiosTransport, CoexistenceDetector, TelemetryProvider};
pub use coexistence::ProcessCoexistenceDetector;
pub use process_terminator::{MockProcessTerminator, ProcessTerminator, Win32ProcessTerminator};
pub use task_scheduler::{
    build_boot_safe_task_xml, build_logon_task_xml, parse_command_line, xml_escape,
    TaskSchedulerAutostartStore,
};
pub use telemetry::SystemTelemetryProvider;
pub use wmi_bios::WindowsWmiBios;

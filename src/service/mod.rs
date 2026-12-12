// İş mantığı ve kontrol katmanı / Business logic and orchestration service layer
pub mod autostart_service;
pub mod boot_safe;
pub mod curve_evaluator;
pub mod fan_commands;
pub mod fan_controller;
pub mod fan_profile_store;
pub mod hardware_discovery;
pub mod monitor_service;
pub mod probe_formatter;
pub mod ring_buffer;
pub mod thermal_guard;
pub mod watchdog;

pub use autostart_service::AutostartService;
pub use boot_safe::{run_boot_safe, run_boot_safe_live};
pub use curve_evaluator::CurveEvaluator;
pub use fan_controller::FanController;
pub use fan_profile_store::ProfileError;
pub use monitor_service::MonitorService;
pub use probe_formatter::format_probe_report;
pub use ring_buffer::RingBuffer;
pub use thermal_guard::ThermalGuard;
pub use watchdog::EcWatchdog;

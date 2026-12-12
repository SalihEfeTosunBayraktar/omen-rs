use crate::config::{AppConfig, ConfigBundle};
use crate::hardware::{BiosTransport, WindowsWmiBios};
use crate::model::error::ServiceError;
use crate::model::hardware::{AdapterStatus, ThermalProfile};
use crate::service::FanController;

// Kilit ekranı açılış koruması: pasif keşif sonrası BIOS Otomatik (0x1A) uygular / Lock-screen boot-safe
pub fn run_boot_safe<B: BiosTransport>(
    bios: B,
    config: AppConfig,
    saved_profile: ThermalProfile,
    on_battery_override: Option<bool>,
) -> Result<FanController<B>, ServiceError> {
    let mut controller = FanController::new(bios, config, false);
    let snapshot = controller.discover_hardware()?;
    let on_battery = on_battery_override
        .unwrap_or_else(|| snapshot.adapter_status == Some(AdapterStatus::Battery));
    // 0x2E {0,0} ve 0x10 göndermeden fanControlByBios=1 ile BIOS devri yapar / Safe 0x1A BIOS handback
    controller.restore_auto_mode(Some((saved_profile, on_battery)))?;
    Ok(controller)
}

// Canlı Windows WMI bağlantısıyla açılış korumasını yürütür / Runs live boot-safe handback via WMI
pub fn run_boot_safe_live(bundle: &ConfigBundle) -> Result<(), ServiceError> {
    let bios = WindowsWmiBios::new(bundle.app.wmi.clone());
    run_boot_safe(
        bios,
        bundle.app.clone(),
        bundle.user_settings.saved_thermal_profile,
        None,
    )
    .map(|_| ())
}

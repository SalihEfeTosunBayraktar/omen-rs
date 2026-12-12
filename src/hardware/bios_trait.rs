use crate::model::error::HardwareError;
use crate::model::hardware::WmiOutSize;
use crate::model::telemetry::{CoexistenceStats, SystemTelemetry};

// HP WMI BIOS soyutlama arayüzü / Abstraction over HP WMI BIOS transport for DI and testing
pub trait BiosTransport: Send + Sync {
    // WMI metodunu belirtilen komut ve çıktı boyutuyla çağırır / Invokes WMI BIOS method
    fn call_wmi(
        &self,
        cmd: u32,
        cmd_type: u32,
        payload: &[u8],
        out_size: WmiOutSize,
    ) -> Result<Vec<u8>, HardwareError>;

    // Sürecin yönetici yetkisine sahip olup olmadığını bildirir / Reports whether process is elevated
    fn is_elevated(&self) -> bool;
}

// Yönetici yetkisi gerektirmeyen sistem telemetri sağlayıcısı / Non-admin telemetry provider trait
pub trait TelemetryProvider: Send {
    // Güncel CPU, bellek, GPU ve güç verilerini toplar / Collects live system telemetry
    fn collect_telemetry(&mut self) -> SystemTelemetry;
}

// Omen Gaming Hub süreç çakışma tarayıcısı / Read-only HP OGH coexistence scanner trait
pub trait CoexistenceDetector: Send {
    // Çalışan OGH süreçlerini tarar ve RAM toplamını hesaplar / Scans running OGH processes
    fn scan_coexistence(&mut self) -> CoexistenceStats;
}

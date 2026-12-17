use crate::config::AppConfig;
use crate::backend::BiosTransport;
use crate::model::error::{HardwareError, ServiceError};
use crate::model::hardware::{
    FanMode, FanTable, GpuPowerPreset, HardwareSnapshot, ThermalPolicyVersion, ThermalProfile,
};
use crate::service::fan_commands::{self, MAX_FAN_ON_BYTE};
use crate::service::hardware_discovery;

// HP Victus 8C9C güvenli fan ve termal denetleyici / Safe HP Victus 8C9C fan and thermal controller
pub struct FanController<B: BiosTransport> {
    bios: B,
    config: AppConfig,
    safe_mode: bool,
    policy_version: ThermalPolicyVersion,
    fan_table: Option<FanTable>,
    active_mode: FanMode,
    last_profile: ThermalProfile,
}

impl<B: BiosTransport> FanController<B> {
    pub fn new(bios: B, config: AppConfig, safe_mode: bool) -> Self {
        Self {
            bios,
            config,
            safe_mode,
            policy_version: ThermalPolicyVersion::V1,
            fan_table: None,
            active_mode: FanMode::Auto,
            last_profile: ThermalProfile::Balanced,
        }
    }

    pub fn bios(&self) -> &B {
        &self.bios
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    pub fn is_safe_mode(&self) -> bool {
        self.safe_mode
    }

    pub fn set_safe_mode(&mut self, enabled: bool) {
        self.safe_mode = enabled;
    }

    pub fn active_mode(&self) -> FanMode {
        self.active_mode
    }

    pub fn policy_version(&self) -> ThermalPolicyVersion {
        self.policy_version
    }

    pub fn fan_table(&self) -> Option<&FanTable> {
        self.fan_table.as_ref()
    }

    // Pasif keşfi çalıştırır ve politika sürümü ile fan tablosunu önbelleğe alır / Runs passive discovery
    pub fn discover_hardware(&mut self) -> Result<HardwareSnapshot, HardwareError> {
        let snapshot = hardware_discovery::discover_hardware(&self.bios, &self.config)?;
        if let Some(ref design) = snapshot.design_data {
            self.policy_version = design.thermal_policy;
        }
        if let Some(ref table) = snapshot.fan_table {
            self.fan_table = Some(table.clone());
        }
        Ok(snapshot)
    }

    // 8C9C yasaklı 1..17 aralığını ve fan tablosu sınırlarını denetler / Enforces 8C9C fan level bounds
    pub fn validate_fan_level(&self, level: u8) -> Result<(), ServiceError> {
        let safety = &self.config.fan_safety;
        if level == safety.auto_level {
            return Ok(());
        }
        let (min, max) = self.active_fan_bounds();
        if (level >= safety.forbidden_min_level && level <= safety.forbidden_max_level)
            || level < min
            || level > max
        {
            return Err(ServiceError::InvalidFanLevel { level, min, max });
        }
        Ok(())
    }

    pub fn active_fan_bounds(&self) -> (u8, u8) {
        let safety = &self.config.fan_safety;
        self.fan_table.as_ref().map_or(
            (safety.fallback_min_level, safety.fallback_max_level),
            |t| (t.min_level, t.max_level),
        )
    }

    // Termal profili V0/V1 sürümüne göre 0x1A ile uygular / Applies V0/V1 thermal policy via 0x1A
    pub fn set_thermal_profile(
        &mut self,
        profile: ThermalProfile,
        _on_battery: bool,
    ) -> Result<(), ServiceError> {
        self.ensure_writable()?;
        let fan_by_bios = self.active_mode == FanMode::Auto;
        fan_commands::write_policy_for_version(
            &self.bios,
            &self.config,
            self.policy_version,
            profile,
            fan_by_bios,
        )?;
        self.last_profile = profile;
        Ok(())
    }

    // Güvenli manuel fan hızı uygular / Applies validated manual fan levels with EC trigger
    pub fn set_manual_fan_levels(
        &mut self,
        cpu_level: u8,
        gpu_level: u8,
    ) -> Result<(), ServiceError> {
        self.ensure_writable()?;
        self.validate_fan_level(cpu_level)?;
        self.validate_fan_level(gpu_level)?;
        let auto = self.config.fan_safety.auto_level;
        if cpu_level == auto && gpu_level == auto {
            return self.restore_auto_mode(None);
        }
        if cpu_level == auto || gpu_level == auto {
            let (min, max) = self.active_fan_bounds();
            return Err(ServiceError::InvalidFanLevel { level: auto, min, max });
        }
        fan_commands::prepare_software_fan_transition(
            &self.bios,
            &self.config,
            self.active_mode,
            self.policy_version,
            self.last_profile,
        )?;
        fan_commands::trigger_ec_watchdog(&self.bios, &self.config)?;
        fan_commands::write_fan_levels(&self.bios, &self.config, cpu_level, gpu_level)?;
        self.active_mode = FanMode::Manual { cpu_level, gpu_level };
        Ok(())
    }

    // Özel eğri değerlendirmesinden çıkan fan seviyesini uygular / Applies evaluated curve fan level
    pub fn set_curve_fan_level(&mut self, level: u8) -> Result<(), ServiceError> {
        self.ensure_writable()?;
        self.validate_fan_level(level)?;
        fan_commands::prepare_software_fan_transition(
            &self.bios,
            &self.config,
            self.active_mode,
            self.policy_version,
            self.last_profile,
        )?;
        if level != self.config.fan_safety.auto_level {
            fan_commands::trigger_ec_watchdog(&self.bios, &self.config)?;
        }
        fan_commands::write_fan_levels(&self.bios, &self.config, level, level)?;
        self.active_mode = FanMode::Curve { cpu_level: level, gpu_level: level };
        Ok(())
    }

    // Maksimum fanı açar veya 8C9C güvenli hava akışı devriyle BIOS Otomatiğe bırakır / Enables or safely releases Max Fan
    pub fn set_max_fan(
        &mut self,
        enabled: bool,
        restore_profile: Option<(ThermalProfile, bool)>,
    ) -> Result<(), ServiceError> {
        self.ensure_writable()?;
        if enabled {
            fan_commands::trigger_ec_watchdog(&self.bios, &self.config)?;
            fan_commands::write_max_fan_flag(&self.bios, &self.config, MAX_FAN_ON_BYTE)?;
            self.active_mode = FanMode::MaxFan;
            return Ok(());
        }
        let profile = restore_profile.map_or(self.last_profile, |(p, _)| p);
        let handoff = self.active_fan_bounds().1;
        fan_commands::release_max_fan_to_auto(
            &self.bios,
            &self.config,
            self.policy_version,
            profile,
            handoff,
        )?;
        self.last_profile = profile;
        self.active_mode = FanMode::Auto;
        Ok(())
    }

    // BIOS otomatik kontrolüne 0x2E {0,0} ve 0x10 göndermeden geri döner / Hands control to BIOS Auto safely
    pub fn restore_auto_mode(
        &mut self,
        restore_profile: Option<(ThermalProfile, bool)>,
    ) -> Result<(), ServiceError> {
        self.ensure_writable()?;
        let profile = restore_profile.map_or(self.last_profile, |(p, _)| p);
        if self.active_mode == FanMode::MaxFan {
            let handoff = self.active_fan_bounds().1;
            fan_commands::release_max_fan_to_auto(
                &self.bios,
                &self.config,
                self.policy_version,
                profile,
                handoff,
            )?;
        } else {
            // 0x2E {0,0} fanları durdurur; BIOS Otomatik için 0x1A fanControlByBios=1 gönderilir / BIOS handback
            fan_commands::write_policy_for_version(
                &self.bios,
                &self.config,
                self.policy_version,
                profile,
                true,
            )?;
        }
        self.last_profile = profile;
        self.active_mode = FanMode::Auto;
        Ok(())
    }

    // 0x21 tepe sıcaklığını koruyarak GPU güç ön ayarını yazar / Writes 0x22 preserving peakTemp
    pub fn set_gpu_power_preset(&self, preset: GpuPowerPreset) -> Result<(), ServiceError> {
        self.ensure_writable()?;
        fan_commands::write_gpu_power_preserving_peak(&self.bios, &self.config, preset)?;
        Ok(())
    }

    // Klavye arka ışığını güvenli mod kilidiyle değiştirir / Toggles keyboard backlight under safe mode
    pub fn set_backlight(&self, enabled: bool) -> Result<(), ServiceError> {
        self.ensure_writable()?;
        fan_commands::write_backlight(&self.bios, &self.config, enabled)?;
        Ok(())
    }

    // Yalnız Manual/Curve/MaxFan modlarında EC canlı tutma sinyali yollar / Sends EC keep-alive heartbeat
    pub fn send_keepalive_pulse(&self) -> Result<bool, ServiceError> {
        self.ensure_writable()?;
        fan_commands::send_mode_keepalive(&self.bios, &self.config, self.active_mode)
    }

    fn ensure_writable(&self) -> Result<(), ServiceError> {
        if self.safe_mode {
            Err(ServiceError::SafeModeBlocked)
        } else {
            Ok(())
        }
    }
}

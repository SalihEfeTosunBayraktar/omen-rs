use crate::config::wmi_config::WmiConfig;

const MAX_PLAUSIBLE_TEMP_C: f32 = 150.0;
#[cfg(windows)]
const WQL_LANGUAGE: &str = "WQL";

// Ham termal bölge değerini santigrata çevirir / Converts raw Kelvin/deci-Kelvin reading to Celsius
pub fn convert_thermal_zone_celsius(raw_temp: u32, config: &WmiConfig) -> Option<f32> {
    if raw_temp == 0 {
        return None;
    }
    let raw = raw_temp as f32;
    let kelvin = if raw >= config.kelvin_decikelvin_threshold {
        raw / config.kelvin_decikelvin_divisor
    } else {
        raw
    };
    let celsius = kelvin - config.kelvin_offset;
    if celsius > 0.0 && celsius < MAX_PLAUSIBLE_TEMP_C {
        Some(celsius)
    } else {
        None
    }
}

// Kalıcı iş parçacığı yerel root\cimv2 WMI termal okuyucu / Persistent thread-local thermal reader
pub struct ThermalWmiReader {
    config: WmiConfig,
}

impl ThermalWmiReader {
    pub fn new(config: WmiConfig) -> Self {
        Self { config }
    }

    // Kalıcı WMI oturumunu yeniden kullanarak sıcaklığı okur / Reads CPU temp reusing WMI session
    pub fn read_celsius(&mut self) -> Option<f32> {
        read_cpu_thermal_celsius(&self.config)
    }
}

// Kalıcı oturumlu CPU termal okuma işlevi / Cached-session CPU thermal zone reader
#[cfg(windows)]
pub fn read_cpu_thermal_celsius(config: &WmiConfig) -> Option<f32> {
    use crate::hardware::wmi_session::{get_cached_services, invalidate_cached_session};

    let ns = &config.perf_namespace;
    let first = get_cached_services(ns)
        .ok()
        .map(|svc| win_impl::query_thermal_zones(&svc, config));
    match first {
        Some(Ok(temp)) => temp,
        _ => {
            invalidate_cached_session(ns);
            let svc = get_cached_services(ns).ok()?;
            win_impl::query_thermal_zones(&svc, config).ok().flatten()
        }
    }
}

#[cfg(not(windows))]
pub fn read_cpu_thermal_celsius(_config: &WmiConfig) -> Option<f32> {
    None
}

#[cfg(windows)]
mod win_impl {
    use windows::core::BSTR;
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
        WBEM_INFINITE,
    };

    use super::{convert_thermal_zone_celsius, WQL_LANGUAGE};
    use crate::config::wmi_config::WmiConfig;
    use crate::hardware::wmi_com::get_property;
    use crate::hardware::wmi_variant::{variant_to_string, variant_to_u32};

    pub(super) fn query_thermal_zones(
        services: &IWbemServices,
        config: &WmiConfig,
    ) -> Result<Option<f32>, ()> {
        let enumerator = unsafe {
            services
                .ExecQuery(
                    &BSTR::from(WQL_LANGUAGE),
                    &BSTR::from(config.thermal_zone_query.as_str()),
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                )
                .map_err(|_| ())?
        };
        let mut best_temp: Option<f32> = None;
        loop {
            let mut objects: [Option<IWbemClassObject>; 1] = [None];
            let mut returned = 0u32;
            let hr = unsafe { enumerator.Next(WBEM_INFINITE, &mut objects, &mut returned) };
            if hr.is_err() || returned == 0 {
                break;
            }
            if let Some(celsius) = objects[0]
                .as_ref()
                .and_then(|obj| read_zone_temp_if_matching(obj, config))
            {
                best_temp = Some(best_temp.map_or(celsius, |cur| cur.max(celsius)));
            }
        }
        Ok(best_temp)
    }

    fn read_zone_temp_if_matching(obj: &IWbemClassObject, config: &WmiConfig) -> Option<f32> {
        let name = get_property(obj, &config.field_tz_name)
            .ok()
            .and_then(|v| variant_to_string(&v).ok())
            .unwrap_or_default();
        if !name.starts_with(&config.thermal_zone_prefix) {
            return None;
        }
        let raw = get_property(obj, &config.field_tz_temp)
            .ok()
            .and_then(|v| variant_to_u32(&v).ok())
            .unwrap_or(0);
        convert_thermal_zone_celsius(raw, config)
    }
}

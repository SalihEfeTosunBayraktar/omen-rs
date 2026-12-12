use crate::config::wmi_config::WmiConfig;

// Windows COM üzerinden kalıcı HP hpqBIntM WMI BIOS taşıyıcısı / Persistent Windows COM WMI transport
pub struct WindowsWmiBios {
    config: WmiConfig,
    #[cfg(windows)]
    elevated: bool,
}

impl WindowsWmiBios {
    pub fn new(config: WmiConfig) -> Self {
        Self {
            config,
            #[cfg(windows)]
            elevated: crate::hardware::wmi_com::is_process_elevated(),
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use windows::core::{BSTR, HSTRING, PCWSTR};
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
        WBEM_INFINITE,
    };

    use super::WindowsWmiBios;
    use crate::hardware::bios_trait::BiosTransport;
    use crate::hardware::wmi_codec::{map_return_code, pad_input_payload};
    use crate::hardware::wmi_com::{get_property, map_win_error, put_property};
    use crate::hardware::wmi_session::{
        get_cached_services, get_or_resolve_instance_path, invalidate_cached_session,
    };
    use crate::hardware::wmi_variant::{
        bytes_to_variant, object_to_variant, u32_to_variant, variant_to_bytes, variant_to_object,
        variant_to_string, variant_to_u32,
    };
    use crate::model::error::HardwareError;
    use crate::model::hardware::WmiOutSize;

    const WQL_LANGUAGE: &str = "WQL";

    impl WindowsWmiBios {
        fn find_instance_path(&self, services: &IWbemServices) -> Result<String, HardwareError> {
            let enumerator = unsafe {
                services
                    .ExecQuery(
                        &BSTR::from(WQL_LANGUAGE),
                        &BSTR::from(self.config.bios_query.as_str()),
                        WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                        None,
                    )
                    .map_err(|e| map_win_error(e, "ExecQuery(hpqBIntM)"))?
            };
            let mut objects: [Option<IWbemClassObject>; 1] = [None];
            let mut returned = 0u32;
            unsafe {
                enumerator
                    .Next(WBEM_INFINITE, &mut objects, &mut returned)
                    .ok()
                    .map_err(|e| map_win_error(e, "IEnumWbemClassObject::Next"))?;
            }
            let instance = objects[0]
                .as_ref()
                .ok_or_else(|| HardwareError::Transport("no hpqBIntM instance found".into()))?;
            let path_var = get_property(instance, &self.config.field_path)?;
            variant_to_string(&path_var)
        }

        fn build_data_in(
            &self,
            services: &IWbemServices,
            cmd: u32,
            cmd_type: u32,
            payload: &[u8],
        ) -> Result<IWbemClassObject, HardwareError> {
            let mut class_obj: Option<IWbemClassObject> = None;
            unsafe {
                services
                    .GetObject(
                        &BSTR::from(self.config.input_class.as_str()),
                        Default::default(),
                        None,
                        Some(&mut class_obj),
                        None,
                    )
                    .map_err(|e| map_win_error(e, "GetObject(hpqBDataIn)"))?;
            }
            let input_class = class_obj
                .ok_or_else(|| HardwareError::Transport("hpqBDataIn class missing".into()))?;
            let instance = unsafe {
                input_class
                    .SpawnInstance(0)
                    .map_err(|e| map_win_error(e, "SpawnInstance(hpqBDataIn)"))?
            };
            let padded = pad_input_payload(payload, self.config.min_input_size);
            let cfg = &self.config;
            put_property(&instance, &cfg.field_sign, &bytes_to_variant(&cfg.signature)?)?;
            put_property(&instance, &cfg.field_command, &u32_to_variant(cmd))?;
            put_property(&instance, &cfg.field_command_type, &u32_to_variant(cmd_type))?;
            put_property(&instance, &cfg.field_size, &u32_to_variant(padded.len() as u32))?;
            put_property(&instance, &cfg.field_data_in, &bytes_to_variant(&padded)?)?;
            Ok(instance)
        }

        fn build_method_params(
            &self,
            services: &IWbemServices,
            method_name: &str,
            data_in: &IWbemClassObject,
        ) -> Result<IWbemClassObject, HardwareError> {
            let mut class_obj: Option<IWbemClassObject> = None;
            unsafe {
                services
                    .GetObject(
                        &BSTR::from(self.config.bios_class.as_str()),
                        Default::default(),
                        None,
                        Some(&mut class_obj),
                        None,
                    )
                    .map_err(|e| map_win_error(e, "GetObject(hpqBIntM)"))?;
            }
            let bios_class = class_obj
                .ok_or_else(|| HardwareError::Transport("hpqBIntM class missing".into()))?;
            let mut in_sig: Option<IWbemClassObject> = None;
            let wide_method = HSTRING::from(method_name);
            unsafe {
                bios_class
                    .GetMethod(PCWSTR(wide_method.as_ptr()), 0, &mut in_sig, std::ptr::null_mut())
                    .map_err(|e| map_win_error(e, "GetMethod"))?;
            }
            let sig = in_sig
                .ok_or_else(|| HardwareError::Transport("method InParams schema missing".into()))?;
            let params = unsafe {
                sig.SpawnInstance(0)
                    .map_err(|e| map_win_error(e, "SpawnInstance(InParams)"))?
            };
            put_property(&params, &self.config.param_in_data, &object_to_variant(data_in)?)?;
            Ok(params)
        }

        fn parse_out_params(
            &self,
            out_params: &IWbemClassObject,
            out_size: WmiOutSize,
        ) -> Result<Vec<u8>, HardwareError> {
            let out_var = get_property(out_params, &self.config.param_out_data)?;
            let out_obj = variant_to_object(&out_var)?;
            let rc_var = get_property(&out_obj, &self.config.field_return_code)?;
            let return_code = variant_to_u32(&rc_var)?;
            map_return_code(return_code, &self.config.return_codes)?;
            if out_size == WmiOutSize::Bytes0 {
                return Ok(Vec::new());
            }
            let data_var = get_property(&out_obj, &self.config.field_data_out)?;
            variant_to_bytes(&data_var)
        }

        fn execute_once(
            &self,
            cmd: u32,
            cmd_type: u32,
            payload: &[u8],
            out_size: WmiOutSize,
        ) -> Result<Vec<u8>, HardwareError> {
            let ns = &self.config.namespace;
            let services = get_cached_services(ns)?;
            let instance_path = get_or_resolve_instance_path(ns, |s| self.find_instance_path(s))?;
            let method_name = self.config.method_name(out_size);
            let data_in = self.build_data_in(&services, cmd, cmd_type, payload)?;
            let in_params = self.build_method_params(&services, method_name, &data_in)?;
            let mut out_params: Option<IWbemClassObject> = None;
            unsafe {
                services
                    .ExecMethod(
                        &BSTR::from(instance_path.as_str()),
                        &BSTR::from(method_name),
                        Default::default(),
                        None,
                        &in_params,
                        Some(&mut out_params),
                        None,
                    )
                    .map_err(|e| map_win_error(e, method_name))?;
            }
            let out = out_params
                .ok_or_else(|| HardwareError::Transport("ExecMethod returned no OutParams".into()))?;
            self.parse_out_params(&out, out_size)
        }
    }

    impl BiosTransport for WindowsWmiBios {
        fn call_wmi(
            &self,
            cmd: u32,
            cmd_type: u32,
            payload: &[u8],
            out_size: WmiOutSize,
        ) -> Result<Vec<u8>, HardwareError> {
            match self.execute_once(cmd, cmd_type, payload, out_size) {
                Err(HardwareError::Transport(_)) => {
                    invalidate_cached_session(&self.config.namespace);
                    self.execute_once(cmd, cmd_type, payload, out_size)
                }
                other => other,
            }
        }

        fn is_elevated(&self) -> bool {
            self.elevated
        }
    }
}

#[cfg(not(windows))]
impl crate::hardware::bios_trait::BiosTransport for WindowsWmiBios {
    fn call_wmi(
        &self,
        _cmd: u32,
        _cmd_type: u32,
        _payload: &[u8],
        _out_size: crate::model::hardware::WmiOutSize,
    ) -> Result<Vec<u8>, crate::model::error::HardwareError> {
        Err(crate::model::error::HardwareError::UnsupportedPlatform(
            "Windows WMI required".into(),
        ))
    }

    fn is_elevated(&self) -> bool {
        false
    }
}

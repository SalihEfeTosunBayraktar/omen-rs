use std::collections::HashMap;
use std::sync::Mutex;

use crate::config::AppConfig;
use crate::backend::{BiosTransport, CoexistenceDetector, TelemetryProvider};
use crate::model::error::HardwareError;
use crate::model::hardware::WmiOutSize;
use crate::model::telemetry::{CoexistenceStats, SystemTelemetry};

// Kaydedilmiş tekil WMI çağrısı / Recorded WMI BIOS call for assertion in unit tests
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedWmiCall {
    pub cmd: u32,
    pub cmd_type: u32,
    pub payload: Vec<u8>,
    pub out_size: WmiOutSize,
}

type ResponseMap = HashMap<(u32, u32), Result<Vec<u8>, HardwareError>>;

// Deterministik WMI BIOS test taklidi / Deterministic mock BiosTransport for unit testing
pub struct MockBiosTransport {
    elevated: bool,
    force_error: Mutex<Option<HardwareError>>,
    responses: Mutex<ResponseMap>,
    calls: Mutex<Vec<RecordedWmiCall>>,
}

impl MockBiosTransport {
    pub fn new(elevated: bool) -> Self {
        Self {
            elevated,
            force_error: Mutex::new(None),
            responses: Mutex::new(HashMap::new()),
            calls: Mutex::new(Vec::new()),
        }
    }

    // HP Victus 16-s1xxx 8C9C tipik yanıtlarıyla hazır mock üretir / Builds Victus 8C9C mock fixture
    pub fn victus_8c9c(config: &AppConfig, policy_byte: u8) -> Self {
        let mock = Self::new(true);
        let cmds = &config.wmi.commands;
        let types = &config.wmi.command_types;
        mock.set_response(
            cmds.gaming,
            types.get_system_design_data,
            Ok(vec![0, 0, 0, policy_byte, 0x01, 80, 0, 0x03, 140]),
        );
        mock.set_response(cmds.gaming, types.get_fan_type, Ok(vec![0x21, 0, 0, 0]));
        mock.set_response(
            cmds.gaming,
            types.get_fan_table,
            Ok(vec![2, 3, 20, 22, 30, 35, 38, 42, 55, 58, 52, 0, 0, 0]),
        );
        mock.set_response(cmds.gaming, types.get_fan_level, Ok(vec![24, 26, 0, 0]));
        mock.set_response(cmds.gaming, types.get_max_fan, Ok(vec![0, 0, 0, 0]));
        mock.set_response(cmds.gaming, types.get_gpu_power, Ok(vec![0, 1, 1, 87]));
        mock.set_response(cmds.legacy_read, types.get_gpu_mode, Ok(vec![0, 0, 0, 0]));
        mock.set_response(
            cmds.keyboard,
            types.get_backlight,
            Ok(vec![config.wmi.backlight_on, 0, 0, 0]),
        );
        mock.set_response(cmds.gaming, types.get_kbd_topology, Ok(vec![0, 0, 0, 0]));
        mock.set_response(cmds.keyboard, types.get_color_table, Ok(mock_color_table(config)));
        mock.set_response(cmds.legacy_read, types.get_adapter, Ok(vec![1, 0, 0, 0]));
        mock.set_response(cmds.gaming, types.get_fan_count_trigger, Ok(vec![2, 0, 0, 0]));
        mock.set_response(cmds.gaming, types.set_fan_mode, Ok(Vec::new()));
        mock.set_response(cmds.gaming, types.set_fan_level, Ok(Vec::new()));
        mock.set_response(cmds.gaming, types.set_max_fan, Ok(Vec::new()));
        mock.set_response(cmds.gaming, types.set_gpu_power, Ok(Vec::new()));
        mock
    }

    pub fn set_response(&self, cmd: u32, cmd_type: u32, result: Result<Vec<u8>, HardwareError>) {
        if let Ok(mut map) = self.responses.lock() {
            map.insert((cmd, cmd_type), result);
        }
    }

    pub fn set_force_error(&self, err: Option<HardwareError>) {
        if let Ok(mut slot) = self.force_error.lock() {
            *slot = err;
        }
    }

    pub fn recorded_calls(&self) -> Vec<RecordedWmiCall> {
        self.calls
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn clear_calls(&self) {
        if let Ok(mut guard) = self.calls.lock() {
            guard.clear();
        }
    }
}

// Four distinct zone colours in the 0x02 colour table layout from config
fn mock_color_table(config: &AppConfig) -> Vec<u8> {
    let kb = &config.keyboard;
    let mut table = vec![0u8; kb.color_table_size];
    table[kb.zone_count_index] = 4;
    let rgb = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
    table[kb.rgb_offset..kb.rgb_offset + rgb.len()].copy_from_slice(&rgb);
    table
}

impl BiosTransport for MockBiosTransport {
    fn call_wmi(
        &self,
        cmd: u32,
        cmd_type: u32,
        payload: &[u8],
        out_size: WmiOutSize,
    ) -> Result<Vec<u8>, HardwareError> {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push(RecordedWmiCall {
                cmd,
                cmd_type,
                payload: payload.to_vec(),
                out_size,
            });
        }
        if let Ok(guard) = self.force_error.lock() {
            if let Some(err) = guard.as_ref() {
                return Err(err.clone());
            }
        }
        if !self.elevated {
            return Err(HardwareError::AccessDenied("mock non-elevated".into()));
        }
        let guard = self
            .responses
            .lock()
            .map_err(|_| HardwareError::Transport("mock mutex poisoned".into()))?;
        guard
            .get(&(cmd, cmd_type))
            .cloned()
            .unwrap_or_else(|| Ok(vec![0u8; 4]))
    }

    fn is_elevated(&self) -> bool {
        self.elevated
    }
}

// Testler için sabit telemetri sağlayıcısı / Deterministic TelemetryProvider for tests
pub struct MockTelemetryProvider {
    pub snapshot: SystemTelemetry,
}

impl TelemetryProvider for MockTelemetryProvider {
    fn collect_telemetry(&mut self) -> SystemTelemetry {
        self.snapshot.clone()
    }
}

// Testler için sabit OGH çakışma sağlayıcısı / Deterministic CoexistenceDetector for tests
pub struct MockCoexistenceDetector {
    pub stats: CoexistenceStats,
}

impl CoexistenceDetector for MockCoexistenceDetector {
    fn scan_coexistence(&mut self) -> CoexistenceStats {
        self.stats.clone()
    }
}

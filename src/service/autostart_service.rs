use std::path::PathBuf;

use crate::config::AutostartConfig;
use crate::hardware::autostart::{
    build_autostart_command, AutostartStore, RegistryAutostartStore,
};
use crate::hardware::task_scheduler::TaskSchedulerAutostartStore;
use crate::model::error::HardwareError;

// Oturum açılışı otomatik başlatma iş mantığı katmanı / Login autostart orchestration service
pub struct AutostartService {
    store: Box<dyn AutostartStore>,
    config: AutostartConfig,
    exe_path: PathBuf,
}

impl AutostartService {
    // Enjekte edilmiş depo ile servis oluşturur / Builds service with an injected AutostartStore
    pub fn new(
        store: Box<dyn AutostartStore>,
        config: AutostartConfig,
        exe_path: PathBuf,
    ) -> Self {
        Self { store, config, exe_path }
    }

    // Çalışan ikili yol ve HKCU kayıt defteri deposuyla servis kurar / Builds legacy HKCU service
    pub fn for_current_exe(config: AutostartConfig) -> Result<Self, HardwareError> {
        let exe_path = std::env::current_exe().map_err(|err| {
            HardwareError::Transport(format!("failed to resolve current_exe: {err}"))
        })?;
        let store = Box::new(RegistryAutostartStore::new(config.clone()));
        Ok(Self::new(store, config, exe_path))
    }

    // Çalışan ikili yol ve Görev Zamanlayıcı deposuyla yükseltilmiş servis kurar / Builds Task Scheduler service
    pub fn for_task_scheduler(config: AutostartConfig) -> Result<Self, HardwareError> {
        let exe_path = std::env::current_exe().map_err(|err| {
            HardwareError::Transport(format!("failed to resolve current_exe: {err}"))
        })?;
        let store = Box::new(TaskSchedulerAutostartStore::new(config.clone()));
        Ok(Self::new(store, config, exe_path))
    }

    // Kayıt defterindeki mevcut otomatik başlatma durumunu salt okunur sorgular / Read-only status query
    pub fn is_enabled(&self) -> Result<bool, HardwareError> {
        self.store.is_enabled()
    }

    // Seçilen tercihe göre kayıt defteri komut satırını yazar veya kaldırır / Applies autostart choice
    pub fn apply(&self, enabled: bool, start_minimized: bool) -> Result<(), HardwareError> {
        if enabled {
            let cmd = self.command_line(start_minimized);
            self.store.set_enabled(&cmd)
        } else {
            self.store.set_disabled()
        }
    }

    // Geçerli yapılandırma için yazılacak komut satırını üretir / Builds effective autostart command
    pub fn command_line(&self, start_minimized: bool) -> String {
        build_autostart_command(&self.exe_path, start_minimized, &self.config.minimized_arg)
    }
}

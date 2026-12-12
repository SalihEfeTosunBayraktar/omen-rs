use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::AppConfig;
use crate::hardware::{
    ProcessCoexistenceDetector, SystemTelemetryProvider, Win32ProcessTerminator, WindowsWmiBios,
};
use crate::service::MonitorService;
use crate::ui::tray_tooltip::WorkerHiddenState;
use crate::ui::worker::WorkerRunner;
use crate::ui::worker_protocol::{WorkerCommand, WorkerEvent};
use crate::ui::worker_startup::StartupApplyConfig;

const WORKER_THREAD_NAME: &str = "omen-rs-worker";
pub const END_SESSION_WAIT_MS: u64 = 800;

// İşçi kapanış BIOS devrinin tamamlandığını bildiren koşul sinyali / Shutdown completion condvar signal
#[derive(Clone, Default)]
pub struct ShutdownSignal {
    inner: Arc<(Mutex<bool>, Condvar)>,
}

impl ShutdownSignal {
    pub fn new() -> Self {
        Self { inner: Arc::new((Mutex::new(false), Condvar::new())) }
    }

    // Kapanış BIOS devrinin tamamlandığını işaretler ve bekleyenleri uyandırır / Signals completion
    pub fn mark_completed(&self) {
        let (lock, cvar) = &*self.inner;
        if let Ok(mut done) = lock.lock() {
            *done = true;
        }
        cvar.notify_all();
    }

    // Kapanış tamamlanana kadar en fazla belirtilen süre bekler / Waits up to timeout for completion
    pub fn wait_timeout(&self, timeout: Duration) -> bool {
        let (lock, cvar) = &*self.inner;
        let Ok(mut done) = lock.lock() else {
            return false;
        };
        if *done {
            return true;
        }
        let deadline = Instant::now() + timeout;
        while !*done {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let Ok((guard, wait_res)) = cvar.wait_timeout(done, remaining) else {
                return false;
            };
            done = guard;
            if *done {
                return true;
            }
            if wait_res.timed_out() {
                return false;
            }
        }
        true
    }
}

// WM_ENDSESSION anında gizli UI'ı beklemeden işçiye kapanış ileten kanca / Direct end-session shutdown hook
#[derive(Clone)]
pub struct EndSessionHandback {
    cmd_tx: Sender<WorkerCommand>,
    signal: ShutdownSignal,
}

impl EndSessionHandback {
    pub fn new(cmd_tx: Sender<WorkerCommand>, signal: ShutdownSignal) -> Self {
        Self { cmd_tx, signal }
    }

    // Doğrudan Shutdown gönderir ve BIOS Otomatik devri bitene kadar sınırlı bekler / Triggers and waits
    pub fn trigger_and_wait(&self, timeout: Duration) -> bool {
        let _ = self.cmd_tx.send(WorkerCommand::Shutdown);
        self.signal.wait_timeout(timeout)
    }
}

// Arka plan iş parçacığı yaşam döngüsü tutamacı / Handle owning channels and worker thread
pub struct WorkerHandle {
    cmd_tx: Sender<WorkerCommand>,
    evt_rx: Receiver<WorkerEvent>,
    hidden_flag: Arc<AtomicBool>,
    shutdown_signal: ShutdownSignal,
    join: Option<JoinHandle<()>>,
}

impl WorkerHandle {
    // Arka plan donanım ve telemetri iş parçacığını başlatır / Spawns background polling worker
    pub fn spawn(
        config: AppConfig,
        safe_mode: bool,
        refresh_ms: u64,
        repaint_ctx: Option<egui::Context>,
        hidden: WorkerHiddenState,
        startup_apply: StartupApplyConfig,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let hidden_flag = hidden.flag();
        let shutdown_signal = ShutdownSignal::new();
        let worker_signal = shutdown_signal.clone();
        let builder = thread::Builder::new().name(WORKER_THREAD_NAME.to_string());
        let join = builder
            .spawn(move || {
                let bios = WindowsWmiBios::new(config.wmi.clone());
                let telemetry = SystemTelemetryProvider::new(config.clone());
                let coexistence = ProcessCoexistenceDetector::new(config.coexistence.clone());
                let service =
                    MonitorService::new(bios, telemetry, coexistence, config.clone(), safe_mode);
                let mut runner =
                    WorkerRunner::new_with_service(service, config, refresh_ms, evt_tx, repaint_ctx)
                        .with_hidden_state(hidden)
                        .with_startup_apply(startup_apply)
                        .with_shutdown_signal(worker_signal)
                        .with_terminator(Box::new(Win32ProcessTerminator::new()));
                runner.run(cmd_rx);
            })
            .ok();
        Self { cmd_tx, evt_rx, hidden_flag, shutdown_signal, join }
    }

    // Test veya harici yürütücü için kanallarla hafif tutamaç kurar / Builds handle from injected channels
    pub fn from_channels(
        cmd_tx: Sender<WorkerCommand>,
        evt_rx: Receiver<WorkerEvent>,
        hidden_flag: Arc<AtomicBool>,
    ) -> Self {
        Self { cmd_tx, evt_rx, hidden_flag, shutdown_signal: ShutdownSignal::new(), join: None }
    }

    // Tepsi WM_ENDSESSION işleyicisi için kapanış devir kancası klonlar / Clones end-session hook
    pub fn end_session_handback(&self) -> EndSessionHandback {
        EndSessionHandback::new(self.cmd_tx.clone(), self.shutdown_signal.clone())
    }

    // Arka plan iş parçacığının gizli pencere bayrağını günceller / Sets worker window-hidden state
    pub fn set_window_hidden(&self, hidden: bool) {
        self.hidden_flag.store(hidden, Ordering::Relaxed);
    }

    pub fn is_window_hidden(&self) -> bool {
        self.hidden_flag.load(Ordering::Relaxed)
    }

    pub fn send(&self, command: WorkerCommand) {
        let _ = self.cmd_tx.send(command);
    }

    pub fn try_recv(&self) -> Option<WorkerEvent> {
        self.evt_rx.try_recv().ok()
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(WorkerCommand::Shutdown);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

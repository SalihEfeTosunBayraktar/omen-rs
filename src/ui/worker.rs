use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::backend::{
    ProcessCoexistenceDetector, SystemTelemetryProvider, Win32ProcessTerminator, WindowsWmiBios,
};
use crate::config::AppConfig;
use crate::service::worker::{StartupApplyConfig, UiNotifier, WorkerCommand, WorkerEvent, WorkerRunner};
use crate::service::MonitorService;

// Posted by the worker after it queued a new event; the window drains the channel
pub const WM_APP_STATE_UPDATED: u32 = WM_APP + 2;

const WORKER_THREAD_NAME: &str = "omen-rs-worker";

// Wakes the flyout window from the worker thread through its message queue
pub struct HwndNotifier {
    hwnd_raw: isize,
}

impl HwndNotifier {
    pub fn new(hwnd: HWND) -> Self {
        Self { hwnd_raw: hwnd.0 as isize }
    }
}

impl UiNotifier for HwndNotifier {
    fn notify(&self) {
        if self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut c_void);
            let _ = unsafe { PostMessageW(hwnd, WM_APP_STATE_UPDATED, WPARAM(0), LPARAM(0)) };
        }
    }
}

// Startup parameters handed to the hardware worker thread
pub struct WorkerSpawn {
    pub config: AppConfig,
    pub safe_mode: bool,
    pub refresh_ms: u64,
    pub startup_apply: StartupApplyConfig,
}

// Owns the worker thread and its channels; shutdown hands fans back to BIOS Auto
pub struct WorkerHandle {
    cmd_tx: Sender<WorkerCommand>,
    evt_rx: Receiver<WorkerEvent>,
    thread: Option<JoinHandle<()>>,
    done: Option<Receiver<()>>,
    join_timeout: Duration,
}

impl WorkerHandle {
    pub fn spawn(spawn: WorkerSpawn, join_timeout_ms: u64, notifier: Arc<dyn UiNotifier>) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let thread = thread::Builder::new()
            .name(WORKER_THREAD_NAME.to_string())
            .spawn(move || {
                let _done = done_tx;
                run_worker(spawn, cmd_rx, evt_tx, notifier);
            })
            .ok();
        Self {
            cmd_tx,
            evt_rx,
            thread,
            done: Some(done_rx),
            join_timeout: Duration::from_millis(join_timeout_ms),
        }
    }

    // Lightweight handle over injected channels (tests, screenshot mode)
    pub fn from_channels(cmd_tx: Sender<WorkerCommand>, evt_rx: Receiver<WorkerEvent>) -> Self {
        Self { cmd_tx, evt_rx, thread: None, done: None, join_timeout: Duration::ZERO }
    }

    pub fn send(&self, command: WorkerCommand) {
        let _ = self.cmd_tx.send(command);
    }

    pub fn try_recv(&self) -> Option<WorkerEvent> {
        self.evt_rx.try_recv().ok()
    }

    // Requests the BIOS Auto handback and waits a bounded time for the thread to finish
    pub fn shutdown(&mut self) {
        let _ = self.cmd_tx.send(WorkerCommand::Shutdown);
        let (Some(handle), Some(done)) = (self.thread.take(), self.done.take()) else {
            return;
        };
        match done.recv_timeout(self.join_timeout) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                let _ = handle.join();
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_worker(
    spawn: WorkerSpawn,
    cmd_rx: Receiver<WorkerCommand>,
    evt_tx: Sender<WorkerEvent>,
    notifier: Arc<dyn UiNotifier>,
) {
    let config = spawn.config;
    let bios = WindowsWmiBios::new(config.wmi.clone());
    let telemetry = SystemTelemetryProvider::new(config.clone());
    let coexistence = ProcessCoexistenceDetector::new(config.coexistence.clone());
    let service = MonitorService::new(bios, telemetry, coexistence, config.clone(), spawn.safe_mode);
    let mut runner =
        WorkerRunner::new_with_service(service, config, spawn.refresh_ms, evt_tx, Some(notifier))
            .with_startup_apply(spawn.startup_apply)
            .with_terminator(Box::new(Win32ProcessTerminator::new()));
    runner.run(cmd_rx);
}

#![cfg(windows)]

use std::cell::Cell;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, IsWindow, PostMessageW,
    RegisterClassExW, RegisterWindowMessageW, SetWindowLongPtrW, TranslateMessage,
    UnregisterClassW, GWLP_USERDATA, HMENU, MSG, WINDOW_STYLE, WM_CLOSE, WNDCLASSEXW,
    WS_EX_TOOLWINDOW,
};

use crate::ui::tray::{TrayEvent, TrayLabels};
use crate::ui::tray_icon::TrayHicon;
use crate::ui::tray_win32_menu::{
    add_notify_icon, delete_notify_icon, to_wide, tray_wnd_proc, TraySharedState, TrayWndState,
    WM_TRAY_CALLBACK, WM_TRAY_UPDATE_TIP,
};
use crate::ui::worker_handle::EndSessionHandback;

const TRAY_CLASS_NAME: &str = "OmenRsTrayMessageWindow";
const TRAY_THREAD_NAME: &str = "omen-rs-tray";
const TASKBAR_CREATED_MSG: &str = "TaskbarCreated";

// Tepsi iş parçacığının ana pencereyi uyandırmak için paylaştığı atomikler / Shared main-window wake refs
#[derive(Default)]
pub struct Win32TrayWakeRefs {
    pub main_hwnd: Arc<AtomicIsize>,
    pub window_hidden: Arc<AtomicBool>,
}

struct TrayThreadArgs {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    shared: Arc<Mutex<TraySharedState>>,
    icon_registered: Arc<AtomicBool>,
    shutdown_hook: Arc<Mutex<Option<EndSessionHandback>>>,
    event_tx: Sender<TrayEvent>,
    repaint_ctx: Option<egui::Context>,
    wake: Win32TrayWakeRefs,
}

// Yerel Win32 sistem tepsisi iş parçacığı ve pencere tutamacı / Native Win32 tray thread handle
pub struct Win32TrayHandle {
    hwnd_raw: isize,
    shared: Arc<Mutex<TraySharedState>>,
    icon_registered: Arc<AtomicBool>,
    shutdown_hook: Arc<Mutex<Option<EndSessionHandback>>>,
    event_rx: Receiver<TrayEvent>,
    join: Option<JoinHandle<()>>,
}

impl Win32TrayHandle {
    // Görünmez üst-düzey Win32 penceresiyle tepsi iş parçacığını başlatır / Spawns Win32 tray thread
    pub fn spawn(
        rgba: Vec<u8>, width: u32, height: u32, labels: TrayLabels, tooltip: String,
        repaint_ctx: Option<egui::Context>, wake: Win32TrayWakeRefs,
    ) -> Result<Self, String> {
        let shared = Arc::new(Mutex::new(TraySharedState { tooltip, labels }));
        let icon_registered = Arc::new(AtomicBool::new(false));
        let shutdown_hook = Arc::new(Mutex::new(None));
        let (event_tx, event_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let args = TrayThreadArgs {
            rgba, width, height, shared: Arc::clone(&shared),
            icon_registered: Arc::clone(&icon_registered),
            shutdown_hook: Arc::clone(&shutdown_hook), event_tx, repaint_ctx, wake,
        };
        let join = thread::Builder::new()
            .name(TRAY_THREAD_NAME.to_string())
            .spawn(move || run_tray_thread(args, ready_tx))
            .map_err(|err| err.to_string())?;
        let hwnd_raw = match ready_rx.recv() {
            Ok(Ok(raw)) => raw,
            Ok(Err(err)) => { let _ = join.join(); return Err(err); }
            Err(_) => { let _ = join.join(); return Err("tray thread exited before registration".into()); }
        };
        Ok(Self { hwnd_raw, shared, icon_registered, shutdown_hook, event_rx, join: Some(join) })
    }

    pub fn is_icon_registered(&self) -> bool {
        self.icon_registered.load(Ordering::Relaxed)
    }

    pub fn try_recv(&self) -> Option<TrayEvent> {
        self.event_rx.try_recv().ok()
    }

    pub fn set_tooltip(&self, tooltip: String) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.tooltip = tooltip;
        }
        unsafe {
            let hwnd = HWND(self.hwnd_raw as *mut c_void);
            let _ = PostMessageW(hwnd, WM_TRAY_UPDATE_TIP, WPARAM(0), LPARAM(0));
        }
    }

    pub fn set_labels(&self, labels: TrayLabels) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.labels = labels;
        }
    }

    // WM_ENDSESSION kapanış devri için işçi kancasını bağlar / Attaches worker end-session handback hook
    pub fn set_shutdown_hook(&self, hook: EndSessionHandback) {
        if let Ok(mut guard) = self.shutdown_hook.lock() {
            *guard = Some(hook);
        }
    }

    pub(crate) fn raw_tooltip_parts(&self) -> (isize, Arc<Mutex<TraySharedState>>) {
        (self.hwnd_raw, Arc::clone(&self.shared))
    }
}

impl Drop for Win32TrayHandle {
    fn drop(&mut self) {
        if self.hwnd_raw != 0 {
            unsafe {
                let hwnd = HWND(self.hwnd_raw as *mut c_void);
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

fn run_tray_thread(args: TrayThreadArgs, ready_tx: Sender<Result<isize, String>>) {
    let class_w = to_wide(TRAY_CLASS_NAME);
    let (hinstance, hwnd, state_ptr) = match init_tray_window(&class_w, args) {
        Ok(triple) => triple,
        Err(err) => {
            let _ = ready_tx.send(Err(err));
            return;
        }
    };
    let _ = ready_tx.send(Ok(hwnd.0 as isize));
    run_message_loop();
    // Mesaj döngüsü sonrası pencere, durum kutusu ve sınıf temizlenir / Clean up window, state, class
    unsafe {
        if IsWindow(hwnd).as_bool() {
            delete_notify_icon(hwnd);
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(hwnd);
        }
        drop(Box::from_raw(state_ptr));
        let _ = UnregisterClassW(PCWSTR(class_w.as_ptr()), hinstance);
    }
}

fn init_tray_window(
    class_w: &[u16], args: TrayThreadArgs,
) -> Result<(HINSTANCE, HWND, *mut TrayWndState), String> {
    let icon = TrayHicon::from_rgba(&args.rgba, args.width, args.height)?;
    let (hinstance, hwnd) = create_message_window(class_w)?;
    let taskbar_msg_w = to_wide(TASKBAR_CREATED_MSG);
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(PCWSTR(taskbar_msg_w.as_ptr())) };
    let tip = args.shared.lock().map(|g| g.tooltip.clone()).unwrap_or_default();
    let reg_ref = Arc::clone(&args.icon_registered);
    let state_ptr = Box::into_raw(Box::new(TrayWndState {
        icon,
        shared: args.shared,
        icon_registered: args.icon_registered,
        event_tx: args.event_tx,
        repaint_ctx: args.repaint_ctx,
        main_hwnd: args.wake.main_hwnd,
        window_hidden: args.wake.window_hidden,
        shutdown_hook: args.shutdown_hook,
        taskbar_created_msg,
        menu_open: Cell::new(false),
        last_toggle: Cell::new(None),
    }));
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        let added = add_notify_icon(hwnd, WM_TRAY_CALLBACK, (*state_ptr).icon.raw(), &tip);
        reg_ref.store(added, Ordering::Relaxed);
    }
    Ok((hinstance, hwnd, state_ptr))
}

fn create_message_window(class_w: &[u16]) -> Result<(HINSTANCE, HWND), String> {
    unsafe {
        let module = GetModuleHandleW(PCWSTR::null()).map_err(|err| err.to_string())?;
        let hinstance = HINSTANCE(module.0);
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err("RegisterClassExW failed for tray window".into());
        }
        // Görünmez üst-düzey araç penceresi: TaskbarCreated yayınını alır / Invisible top-level window
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(class_w.as_ptr()),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0, 0, 0, 0,
            HWND::default(),
            HMENU::default(),
            hinstance,
            None,
        )
        .map_err(|err| err.to_string())?;
        Ok((hinstance, hwnd))
    }
}

fn run_message_loop() {
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

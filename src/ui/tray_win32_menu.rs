#![cfg(windows)]

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetWindowLongPtrW, PostQuitMessage, SetWindowLongPtrW,
    GWLP_USERDATA, HICON, WM_APP, WM_CLOSE, WM_DESTROY, WM_ENDSESSION, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_NCDESTROY, WM_QUERYENDSESSION, WM_RBUTTONUP,
};

use crate::ui::tray::TrayEvent;
use crate::ui::tray_icon::TrayHicon;
pub(crate) use crate::ui::tray_win32_notify::{
    add_notify_icon, delete_notify_icon, modify_notify_tooltip, to_wide, track_tray_popup_menu,
    MenuSelection, TraySharedState,
};
use crate::ui::tray_win32_wake::{
    invalidate_main_window, is_hwnd_hidden_or_iconic, wake_main_window,
};
use crate::ui::worker_handle::{EndSessionHandback, END_SESSION_WAIT_MS};

pub const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
pub const WM_TRAY_UPDATE_TIP: u32 = WM_APP + 2;
const CLICK_DEBOUNCE_MS: u64 = 250;
const LOW_WORD_MASK: isize = 0xFFFF;

pub struct TrayWndState {
    pub icon: TrayHicon,
    pub shared: Arc<Mutex<TraySharedState>>,
    pub icon_registered: Arc<AtomicBool>,
    pub event_tx: Sender<TrayEvent>,
    pub repaint_ctx: Option<egui::Context>,
    pub main_hwnd: Arc<AtomicIsize>,
    pub window_hidden: Arc<AtomicBool>,
    pub shutdown_hook: Arc<Mutex<Option<EndSessionHandback>>>,
    pub taskbar_created_msg: u32,
    pub menu_open: Cell<bool>,
    pub last_toggle: Cell<Option<Instant>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WakeMode {
    ShowAndFocus,
    WakeSilent,
    RepaintOnly,
}

// Tepsi penceresi Win32 geri çağırım işleyicisi; FFI sınırında panik yakalar / Panic-safe tray WndProc
pub(crate) unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
) -> LRESULT {
    catch_unwind(AssertUnwindSafe(|| dispatch_tray_message(hwnd, msg, wparam, lparam)))
        .unwrap_or(LRESULT(0))
}

unsafe fn dispatch_tray_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(res) = handle_lifecycle_message(hwnd, msg, wparam, lparam) {
        return res;
    }
    let ptr = load_state_ptr(hwnd);
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if let Some((icon_raw, tip, registered)) = read_taskbar_readd_data(ptr, msg) {
        let added = add_notify_icon(hwnd, WM_TRAY_CALLBACK, icon_raw, &tip);
        registered.store(added, Ordering::Relaxed);
        return LRESULT(0);
    }
    match msg {
        WM_TRAY_CALLBACK => {
            match (lparam.0 & LOW_WORD_MASK) as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => handle_tray_left_click(hwnd),
                WM_RBUTTONUP => handle_tray_right_click(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_TRAY_UPDATE_TIP => {
            modify_notify_tooltip(hwnd, &read_shared_tooltip(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// WM_QUERYENDSESSION / WM_ENDSESSION / WM_CLOSE / WM_DESTROY / WM_NCDESTROY işleyicisi / Lifecycle messages
unsafe fn handle_lifecycle_message(
    hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
) -> Option<LRESULT> {
    match msg {
        WM_QUERYENDSESSION => Some(LRESULT(1)),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                handle_end_session(hwnd);
            }
            Some(LRESULT(0))
        }
        WM_CLOSE => {
            delete_notify_icon(hwnd);
            let _ = DestroyWindow(hwnd);
            Some(LRESULT(0))
        }
        WM_DESTROY => {
            delete_notify_icon(hwnd);
            PostQuitMessage(0);
            Some(LRESULT(0))
        }
        WM_NCDESTROY => {
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            Some(DefWindowProcW(hwnd, msg, wparam, lparam))
        }
        _ => None,
    }
}

// Windows kapanışında doğrudan işçiye Shutdown gönderip BIOS devrini sınırla bekler / Bounded end-session handback
unsafe fn handle_end_session(hwnd: HWND) {
    let (hook, pending) = {
        let ptr = load_state_ptr(hwnd);
        if ptr.is_null() {
            return;
        }
        let state = &*ptr;
        let hook = state.shutdown_hook.lock().ok().and_then(|g| g.clone());
        (hook, prepare_tray_event(state, MenuSelection::Exit))
    };
    if let Some(handback) = hook {
        let _ = handback.trigger_and_wait(Duration::from_millis(END_SESSION_WAIT_MS));
    }
    apply_wake_and_repaint(pending.0, pending.1, pending.2);
}

unsafe fn load_state_ptr(hwnd: HWND) -> *const TrayWndState {
    GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayWndState
}

unsafe fn read_taskbar_readd_data(
    ptr: *const TrayWndState, msg: u32,
) -> Option<(HICON, String, Arc<AtomicBool>)> {
    let state = &*ptr;
    if state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg {
        return Some((state.icon.raw(), read_shared_tooltip(ptr), Arc::clone(&state.icon_registered)));
    }
    None
}

unsafe fn read_shared_tooltip(ptr: *const TrayWndState) -> String {
    (*ptr).shared.lock().map(|g| g.tooltip.clone()).unwrap_or_default()
}

// Sol tık debouncing ve olay yayını; uyandırma öncesi ödünç bırakılır / Left-click debounce + wake
unsafe fn handle_tray_left_click(hwnd: HWND) {
    let pending = {
        let ptr = load_state_ptr(hwnd);
        if ptr.is_null() {
            return;
        }
        let state = &*ptr;
        let now = Instant::now();
        let window = Duration::from_millis(CLICK_DEBOUNCE_MS);
        let debounced = state
            .last_toggle
            .get()
            .is_some_and(|p| now.saturating_duration_since(p) < window);
        if debounced {
            return;
        }
        state.last_toggle.set(Some(now));
        prepare_tray_event(state, MenuSelection::TrayLeftClick)
    };
    apply_wake_and_repaint(pending.0, pending.1, pending.2);
}

// TrackPopupMenu ve uyandırma öncesi &TrayWndState ödüncü serbest bırakılır / Drops borrow before Win32 calls
unsafe fn handle_tray_right_click(hwnd: HWND) {
    let labels = {
        let ptr = load_state_ptr(hwnd);
        if ptr.is_null() {
            return;
        }
        let state = &*ptr;
        if state.menu_open.get() {
            return;
        }
        state.menu_open.set(true);
        state.shared.lock().map(|g| g.labels.clone()).unwrap_or_default()
    };
    let selected = track_tray_popup_menu(hwnd, &labels);
    let pending = {
        let ptr = load_state_ptr(hwnd);
        if ptr.is_null() {
            return;
        }
        let state = &*ptr;
        state.menu_open.set(false);
        selected.map(|sel| prepare_tray_event(state, sel))
    };
    if let Some((main_hwnd, wake_mode, repaint_ctx)) = pending {
        apply_wake_and_repaint(main_hwnd, wake_mode, repaint_ctx);
    }
}

fn prepare_tray_event(
    state: &TrayWndState, sel: MenuSelection,
) -> (isize, WakeMode, Option<egui::Context>) {
    let main_hwnd = state.main_hwnd.load(Ordering::Relaxed);
    let hidden = state.window_hidden.load(Ordering::Relaxed) || is_hwnd_hidden_or_iconic(main_hwnd);
    let (event, wake_mode) = match (sel, hidden) {
        (MenuSelection::ToggleWindow, true) => (TrayEvent::ShowWindow, WakeMode::ShowAndFocus),
        (MenuSelection::ToggleWindow, false) => (TrayEvent::HideWindow, WakeMode::RepaintOnly),
        (MenuSelection::TrayLeftClick, true) => (TrayEvent::ShowFromTrayClick, WakeMode::WakeSilent),
        (MenuSelection::TrayLeftClick, false) => (TrayEvent::HideWindow, WakeMode::RepaintOnly),
        (MenuSelection::SetFanAuto, true) => (TrayEvent::SetFanAuto, WakeMode::WakeSilent),
        (MenuSelection::SetFanAuto, false) => (TrayEvent::SetFanAuto, WakeMode::RepaintOnly),
        (MenuSelection::SetMaxFan, true) => (TrayEvent::SetMaxFan, WakeMode::WakeSilent),
        (MenuSelection::SetMaxFan, false) => (TrayEvent::SetMaxFan, WakeMode::RepaintOnly),
        (MenuSelection::Exit, true) => (TrayEvent::Exit, WakeMode::WakeSilent),
        (MenuSelection::Exit, false) => (TrayEvent::Exit, WakeMode::RepaintOnly),
    };
    let _ = state.event_tx.send(event);
    (main_hwnd, wake_mode, state.repaint_ctx.clone())
}

fn apply_wake_and_repaint(main_hwnd: isize, mode: WakeMode, repaint_ctx: Option<egui::Context>) {
    if mode == WakeMode::RepaintOnly {
        // Gizleme akışında repaint önce kuyruklanır ki gizleme sonrası geç gelmesin / Queue repaint before invalidate
        if let Some(ctx) = repaint_ctx { ctx.request_repaint(); }
        let _ = invalidate_main_window(main_hwnd);
        return;
    }
    let _ = wake_main_window(main_hwnd, mode == WakeMode::ShowAndFocus);
    if let Some(ctx) = repaint_ctx { ctx.request_repaint(); }
}

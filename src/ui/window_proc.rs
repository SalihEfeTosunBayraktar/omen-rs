use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, UpdateWindow, PAINTSTRUCT};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetWindowLongPtrW, PostQuitMessage, SetForegroundWindow, ShowWindow,
    GWLP_USERDATA, SW_HIDE, WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
    WM_DPICHANGED, WM_ENDSESSION, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER,
};

use crate::ui::actions::UiAction;
use crate::ui::tray::{
    show_context_menu, tray_glyph_color, CMD_EXIT, CMD_FAN_AUTO, CMD_MAX_FAN, CMD_TOGGLE, WM_APP_TRAY,
};
use crate::ui::tray_icon::system_uses_light_theme;
use crate::ui::tray_recovery::{handle_taskbar_created, handle_tray_retry_timer, is_taskbar_created, TRAY_RETRY_TIMER_ID};
use crate::ui::window::{DeferredWinAction, FlyoutApp};
use crate::ui::window_win32::{position_flyout, px_to_dip, set_cloaked, track_mouse_leave, window_dpi};
use crate::ui::worker::WM_APP_STATE_UPDATED;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_LBUTTONUP_TRAY: u32 = 0x0202;

type AppCell = RefCell<FlyoutApp>;

// Window procedure: every message borrows the app once, side effects run after the borrow ends
pub(crate) unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_QUERYENDSESSION => return LRESULT(1),
        _ => {}
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const AppCell;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let cell = &*ptr;
    if msg == WM_PAINT {
        handle_paint(hwnd, cell);
        return LRESULT(0);
    }
    match dispatch(cell, hwnd, msg, wparam, lparam) {
        Some(action) => {
            execute(hwnd, cell, action);
            LRESULT(0)
        }
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn handle_paint(hwnd: HWND, cell: &AppCell) {
    let mut ps = PAINTSTRUCT::default();
    unsafe { let _ = BeginPaint(hwnd, &mut ps); }
    let redraw = cell.try_borrow_mut().map_or(true, |mut app| app.paint());
    unsafe { let _ = EndPaint(hwnd, &ps); }
    if redraw {
        invalidate(hwnd);
    }
}

fn dispatch(cell: &AppCell, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<DeferredWinAction> {
    let mut app = cell.try_borrow_mut().ok()?;
    let low = (wparam.0 & 0xFFFF) as u32;
    let action = match msg {
        m if is_taskbar_created(m) => {
            handle_taskbar_created(&mut app);
            DeferredWinAction::None
        }
        WM_APP_STATE_UPDATED => app.handle_state_updated(),
        WM_APP_TRAY => tray_message((lparam.0 & 0xFFFF) as u32, &mut app),
        WM_COMMAND => tray_command(low as usize, &mut app),
        WM_TIMER if wparam.0 == TRAY_RETRY_TIMER_ID => {
            handle_tray_retry_timer(&mut app);
            DeferredWinAction::None
        }
        WM_ACTIVATE if low == WA_INACTIVE && app.visible && app.drag.is_none() => app.hide(),
        WM_SETTINGCHANGE => {
            let color = tray_glyph_color(&app.state.bundle.theme, system_uses_light_theme());
            if let Some(tray) = app.tray.as_mut() { tray.recolor(color); }
            DeferredWinAction::None
        }
        WM_DPICHANGED => {
            app.relayout();
            if app.visible { DeferredWinAction::Resize } else { DeferredWinAction::None }
        }
        WM_ENDSESSION if wparam.0 != 0 => {
            app.worker.shutdown();
            DeferredWinAction::None
        }
        WM_CHAR => char::from_u32(wparam.0 as u32).map_or(DeferredWinAction::None, |c| app.on_char(c)),
        WM_KEYDOWN => app.on_key_down(low as u16),
        WM_MOUSELEAVE => app.on_mouse_leave(),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => pointer(&mut app, hwnd, msg, lparam),
        _ => return None,
    };
    Some(action)
}

fn pointer(app: &mut FlyoutApp, hwnd: HWND, msg: u32, lparam: LPARAM) -> DeferredWinAction {
    let dpi = window_dpi(hwnd);
    let x = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
    let y = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
    match msg {
        WM_LBUTTONDOWN => app.on_left_down(x, y),
        WM_LBUTTONUP => app.on_left_up(),
        _ => {
            if !app.tracking_leave {
                app.tracking_leave = track_mouse_leave(hwnd);
            }
            app.on_mouse_move(x, y)
        }
    }
}

fn tray_message(event: u32, app: &mut FlyoutApp) -> DeferredWinAction {
    match event {
        WM_LBUTTONUP_TRAY => app.toggle_flyout(),
        WM_RBUTTONUP | WM_CONTEXTMENU => DeferredWinAction::ContextMenu,
        _ => DeferredWinAction::None,
    }
}

fn tray_command(id: usize, app: &mut FlyoutApp) -> DeferredWinAction {
    match id {
        CMD_TOGGLE => app.toggle_flyout(),
        CMD_FAN_AUTO => app.tray_write(UiAction::ApplyFanAuto),
        CMD_MAX_FAN => app.tray_write(UiAction::SetMaxFan(true)),
        CMD_EXIT => DeferredWinAction::Destroy,
        _ => DeferredWinAction::None,
    }
}

fn execute(hwnd: HWND, cell: &AppCell, action: DeferredWinAction) {
    match action {
        DeferredWinAction::None => {}
        DeferredWinAction::Invalidate => invalidate(hwnd),
        DeferredWinAction::SetCapture => unsafe {
            SetCapture(hwnd);
            invalidate(hwnd);
        },
        DeferredWinAction::ReleaseCapture => unsafe {
            let _ = ReleaseCapture();
            invalidate(hwnd);
        },
        DeferredWinAction::Resize => {
            resize(hwnd, cell, false);
            invalidate(hwnd);
        }
        DeferredWinAction::Show => show(hwnd, cell),
        DeferredWinAction::Hide => unsafe {
            let _ = ReleaseCapture();
            let _ = ShowWindow(hwnd, SW_HIDE);
        },
        DeferredWinAction::ContextMenu => {
            if let Ok(app) = cell.try_borrow() {
                show_context_menu(hwnd, &app.state);
            }
        }
        DeferredWinAction::Destroy => unsafe { let _ = DestroyWindow(hwnd); },
    }
}

// Reveals the flyout only after its first frame is painted, so it never flashes black
pub(crate) fn show(hwnd: HWND, cell: &AppCell) {
    set_cloaked(hwnd, true);
    resize(hwnd, cell, true);
    invalidate(hwnd);
    unsafe {
        let _ = UpdateWindow(hwnd);
    }
    set_cloaked(hwnd, false);
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

fn resize(hwnd: HWND, cell: &AppCell, show: bool) {
    let Ok(mut app) = cell.try_borrow_mut() else { return };
    let (w, h) = (app.layout.width, app.layout.height);
    let (wp, hp, dpi) = position_flyout(hwnd, w, h, show);
    app.apply_resized(wp, hp, dpi);
}

fn invalidate(hwnd: HWND) {
    unsafe { let _ = InvalidateRect(hwnd, None, false); }
}

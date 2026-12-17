use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DWMWINDOWATTRIBUTE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, IsWindowVisible, LoadCursorW, LoadIconW, RegisterClassW, SetWindowPos,
    SystemParametersInfoW, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, IDC_ARROW, SPI_GETWORKAREA,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WNDCLASSW, WNDPROC,
    WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::model::error::UiError;
use crate::ui::d2d::wide_null;
use crate::ui::geometry::{compute_flyout_origin, RectF};

const BASE_DPI: f32 = 96.0;
const WORKAREA_MARGIN_DIP: f32 = 12.0;
// Resource id winresource assigns to the embedded application icon
const APP_ICON_ID: u16 = 1;

// Creates the hidden flyout popup: tool window (no taskbar button), topmost, DWM rounded corners
pub fn create_flyout_hwnd(class_name: &str, title: &str, proc_: WNDPROC) -> Result<HWND, UiError> {
    let hinstance = unsafe { GetModuleHandleW(None) }.map_err(|e| UiError::win("GetModuleHandleW", e))?;
    let class_w = wide_null(class_name);
    let title_w = wide_null(title);
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: proc_,
        hInstance: hinstance.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        hIcon: unsafe { LoadIconW(hinstance, PCWSTR(APP_ICON_ID as usize as *const u16)) }.unwrap_or_default(),
        lpszClassName: PCWSTR(class_w.as_ptr()),
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc) };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST, PCWSTR(class_w.as_ptr()), PCWSTR(title_w.as_ptr()),
            WS_POPUP | WS_CLIPSIBLINGS, 0, 0, 1, 1, None, None, hinstance, None,
        )
    }
    .map_err(|e| UiError::win("CreateWindowExW", e))?;
    set_dwm_u32(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
    Ok(hwnd)
}

fn set_dwm_u32(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, value: u32) {
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, attr, (&value as *const u32).cast::<c_void>(), 4);
    }
}

pub fn apply_dark_mode(hwnd: HWND, dark: bool) {
    set_dwm_u32(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(BOOL::from(dark).as_bool()));
}

// Cloaked windows are composed but not shown: used to paint the first frame before revealing it
pub fn set_cloaked(hwnd: HWND, cloaked: bool) {
    set_dwm_u32(hwnd, DWMWA_CLOAK, u32::from(cloaked));
}

pub fn window_dpi(hwnd: HWND) -> f32 {
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => BASE_DPI,
        dpi => dpi as f32,
    }
}

pub fn dip_to_px(dip: f32, dpi: f32) -> i32 {
    (dip * dpi / BASE_DPI).round() as i32
}

pub fn px_to_dip(px: i32, dpi: f32) -> f32 {
    px as f32 * BASE_DPI / dpi
}

pub fn track_mouse_leave(hwnd: HWND) -> bool {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe { TrackMouseEvent(&mut tme) }.is_ok()
}

fn work_area() -> RectF {
    let mut r = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut r as *mut RECT).cast::<c_void>()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    }
    .is_ok();
    if ok {
        RectF { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 }
    } else {
        RectF::from_xywh(0.0, 0.0, 1920.0, 1040.0)
    }
}

// Sizes and anchors the flyout above the taskbar; only `show` makes it visible (never activates)
pub fn position_flyout(hwnd: HWND, width_dip: f32, height_dip: f32, show: bool) -> (u32, u32, f32) {
    let dpi = window_dpi(hwnd);
    let (w, h) = (dip_to_px(width_dip, dpi).max(1), dip_to_px(height_dip, dpi).max(1));
    let (x, y) = compute_flyout_origin(work_area(), w, h, dip_to_px(WORKAREA_MARGIN_DIP, dpi));
    let needs_show = show && !unsafe { IsWindowVisible(hwnd) }.as_bool();
    let flags = if needs_show { SWP_SHOWWINDOW | SWP_NOACTIVATE } else { SWP_NOACTIVATE };
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, flags);
    }
    (w as u32, h as u32, dpi)
}

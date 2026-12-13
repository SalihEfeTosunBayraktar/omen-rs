#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::mem::size_of;

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, IsWindow, SetWindowLongPtrW, SetWindowPos,
    SystemParametersInfoW, GWL_EXSTYLE, HWND_TOPMOST, SPI_GETWORKAREA, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW,
};

pub use crate::ui::flyout_geometry::{
    compute_flyout_origin, rgb_to_colorref, scale_logical_to_physical, WorkArea,
};

#[cfg(windows)]
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
#[cfg(windows)]
const DWMWA_BORDER_COLOR: u32 = 34;
#[cfg(windows)]
const DWMWCP_ROUND: u32 = 2;

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut c_void,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

// Windows 11 tepsi penceresi stilini (Alt+Tab dışı, yuvarlak köşe, 1px kenarlık) uygular / Applies Win11 flyout style
#[cfg(windows)]
pub fn apply_flyout_window_style(hwnd_raw: isize, border_rgb: (u8, u8, u8)) -> bool {
    let Some(hwnd) = valid_hwnd(hwnd_raw) else {
        return false;
    };
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let updated = (ex_style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        if updated != ex_style {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
        }
        apply_dwm_u32_attr(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        let border = rgb_to_colorref(border_rgb.0, border_rgb.1, border_rgb.2);
        apply_dwm_u32_attr(hwnd, DWMWA_BORDER_COLOR, border);
    }
    true
}

// Tema değişiminde yalnızca DWM kenarlık rengini tazeler / Updates DWM border color on theme switch
#[cfg(windows)]
pub fn apply_flyout_border_color(hwnd_raw: isize, border_rgb: (u8, u8, u8)) -> bool {
    let Some(hwnd) = valid_hwnd(hwnd_raw) else {
        return false;
    };
    unsafe {
        let border = rgb_to_colorref(border_rgb.0, border_rgb.1, border_rgb.2);
        apply_dwm_u32_attr(hwnd, DWMWA_BORDER_COLOR, border);
    }
    true
}

// İmlecin bulunduğu monitör çalışma alanının sağ alt köşesine pencereyi yerleştirir / Positions flyout bottom-right
#[cfg(windows)]
pub fn position_flyout_bottom_right(
    hwnd_raw: isize,
    width_px: i32,
    height_px: i32,
    margin_px: i32,
) -> bool {
    let Some(hwnd) = valid_hwnd(hwnd_raw) else {
        return false;
    };
    let Some(area) = query_active_work_area() else {
        return false;
    };
    let Some((eff_w, eff_h, resize)) = resolve_target_size(hwnd, width_px, height_px) else {
        return false;
    };
    let (x, y) = compute_flyout_origin(area, eff_w, eff_h, margin_px);
    let mut flags = SWP_NOACTIVATE | SWP_FRAMECHANGED;
    if !resize {
        flags |= SWP_NOSIZE;
    }
    let (w, h) = if resize { (eff_w, eff_h) } else { (0, 0) };
    unsafe { SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, flags).is_ok() }
}

#[cfg(not(windows))]
pub fn apply_flyout_window_style(_hwnd_raw: isize, _border_rgb: (u8, u8, u8)) -> bool {
    false
}

#[cfg(not(windows))]
pub fn apply_flyout_border_color(_hwnd_raw: isize, _border_rgb: (u8, u8, u8)) -> bool {
    false
}

#[cfg(not(windows))]
pub fn position_flyout_bottom_right(
    _hwnd_raw: isize,
    _width_px: i32,
    _height_px: i32,
    _margin_px: i32,
) -> bool {
    false
}

#[cfg(windows)]
fn valid_hwnd(raw: isize) -> Option<HWND> {
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut c_void);
    unsafe { IsWindow(hwnd).as_bool() }.then_some(hwnd)
}

#[cfg(windows)]
unsafe fn apply_dwm_u32_attr(hwnd: HWND, attr: u32, value: u32) {
    // Win10'da desteklenmeyen DWM nitelikleri sessizce yoksayılır / Gracefully ignored on Windows 10
    let _ = DwmSetWindowAttribute(
        hwnd.0,
        attr,
        (&value as *const u32).cast::<c_void>(),
        size_of::<u32>() as u32,
    );
}

#[cfg(windows)]
fn resolve_target_size(hwnd: HWND, width_px: i32, height_px: i32) -> Option<(i32, i32, bool)> {
    if width_px > 0 && height_px > 0 {
        return Some((width_px, height_px, true));
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    let w = (rect.right - rect.left).max(0);
    let h = (rect.bottom - rect.top).max(0);
    Some((w, h, false))
}

#[cfg(windows)]
fn query_active_work_area() -> Option<WorkArea> {
    unsafe {
        let mut cursor = POINT::default();
        if GetCursorPos(&mut cursor).is_ok() {
            let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
            if !monitor.is_invalid() {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut info).as_bool() {
                    return Some(rect_to_work_area(info.rcWork));
                }
            }
        }
        let mut rect = RECT::default();
        let ok = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok();
        ok.then(|| rect_to_work_area(rect))
    }
}

#[cfg(windows)]
fn rect_to_work_area(rect: RECT) -> WorkArea {
    WorkArea {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

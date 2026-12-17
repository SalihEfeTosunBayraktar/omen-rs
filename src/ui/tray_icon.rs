use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO, SM_CXSMICON};

use crate::model::error::UiError;
use crate::ui::color::Rgba;
use crate::ui::d2d::wide_null;
use crate::ui::emblem::{emblem_rgba, to_premultiplied_bgra};

const PERSONALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const SYSTEM_LIGHT_VALUE: &str = "SystemUsesLightTheme";
const FALLBACK_ICON_PX: i32 = 16;

// Small-icon size (SM_CXSMICON) for the system DPI: 16 px at 100 %, 20 px at 125 %...
pub fn tray_icon_size_px() -> i32 {
    let px = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    if px > 0 { px } else { FALLBACK_ICON_PX }
}

// Whether the taskbar uses the light theme (tray glyph must then be dark)
pub fn system_uses_light_theme() -> bool {
    let key = wide_null(PERSONALIZE_KEY);
    let value = wide_null(SYSTEM_LIGHT_VALUE);
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_DWORD,
            None, Some((&mut data as *mut u32).cast::<c_void>()), Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && data != 0
}

// Rasterizes the monochrome emblem into an alpha HICON at the exact tray pixel size
pub fn create_emblem_icon(color: Rgba, size: i32) -> Result<HICON, UiError> {
    let size = size.max(1);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let color_bmp: HBITMAP = unsafe { CreateDIBSection(HDC::default(), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
        .map_err(|e| UiError::win("CreateDIBSection", e))?;
    if bits.is_null() {
        unsafe { let _ = DeleteObject(color_bmp); }
        return Err(UiError("CreateDIBSection returned no pixels".into()));
    }
    let pixels = to_premultiplied_bgra(&emblem_rgba(size as usize, color));
    // SAFETY: the DIB holds exactly size*size 32-bit pixels, matching `pixels`
    unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len()) };
    let mask_bmp = unsafe { CreateBitmap(size, size, 1, 1, None) };
    let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask_bmp, hbmColor: color_bmp };
    let icon = unsafe { CreateIconIndirect(&info) }.map_err(|e| UiError::win("CreateIconIndirect", e));
    unsafe {
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
    }
    icon
}

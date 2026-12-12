use crate::config::theme::ThemeConfig;
use crate::ui::window_icon::build_window_icon_rgba;

pub const TRAY_ICON_SIZE: u32 = 32;
const RGBA_BYTES_PER_PIXEL: usize = 4;

// Omen-RS amblemini sistem tepsisi boyutunda RGBA olarak üretir / Builds tray-sized RGBA emblem
pub fn build_tray_icon_rgba(theme: &ThemeConfig) -> (Vec<u8>, u32, u32) {
    let rgba = build_window_icon_rgba(theme, TRAY_ICON_SIZE);
    (rgba, TRAY_ICON_SIZE, TRAY_ICON_SIZE)
}

#[cfg(windows)]
mod win32_icon {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::null_mut;

    use windows::Win32::Foundation::{HANDLE, HWND, TRUE};
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO,
        BITMAPV5HEADER, BI_BITFIELDS, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, DestroyIcon, HICON, ICONINFO,
    };

    use super::{build_tray_icon_rgba, RGBA_BYTES_PER_PIXEL};
    use crate::config::theme::ThemeConfig;

    const MASK_RED: u32 = 0x00FF_0000;
    const MASK_GREEN: u32 = 0x0000_FF00;
    const MASK_BLUE: u32 = 0x0000_00FF;
    const MASK_ALPHA: u32 = 0xFF00_0000;
    const BITS_PER_PIXEL: u16 = 32;
    const COLOR_PLANES: u16 = 1;
    const MONO_PLANES: u32 = 1;
    const MONO_BPP: u32 = 1;

    // Sızıntısız Win32 HICON sarmalayıcısı / Leak-free Win32 HICON RAII wrapper
    pub struct TrayHicon {
        handle: HICON,
    }

    impl TrayHicon {
        // Tema ambleminden doğrudan Win32 HICON üretir / Creates Win32 HICON from theme emblem
        pub fn from_theme(theme: &ThemeConfig) -> Result<Self, String> {
            let (rgba, width, height) = build_tray_icon_rgba(theme);
            Self::from_rgba(&rgba, width, height)
        }

        // 32-bit alfa kanallı RGBA tampondan Win32 HICON üretir / Creates alpha HICON from RGBA
        pub fn from_rgba(rgba: &[u8], width: u32, height: u32) -> Result<Self, String> {
            let expected = (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(RGBA_BYTES_PER_PIXEL);
            if width == 0 || height == 0 || rgba.len() != expected {
                return Err("invalid tray icon RGBA dimensions".into());
            }
            let color_bmp = create_argb_dib(rgba, width, height)?;
            let mask_bmp = match create_monochrome_mask(width, height) {
                Ok(bmp) => bmp,
                Err(err) => {
                    unsafe {
                        let _ = DeleteObject(HGDIOBJ(color_bmp.0));
                    }
                    return Err(err);
                }
            };
            let info = ICONINFO {
                fIcon: TRUE,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let icon_res = unsafe { CreateIconIndirect(&info) };
            // CreateIconIndirect bit eşlemleri kopyalar; GDI tutamaçları hemen bırakılır / Release GDI bitmaps
            unsafe {
                let _ = DeleteObject(HGDIOBJ(color_bmp.0));
                let _ = DeleteObject(HGDIOBJ(mask_bmp.0));
            }
            let handle = icon_res.map_err(|err| err.to_string())?;
            if handle.is_invalid() {
                return Err("CreateIconIndirect returned invalid handle".into());
            }
            Ok(Self { handle })
        }

        pub fn raw(&self) -> HICON {
            self.handle
        }

        pub fn is_valid(&self) -> bool {
            !self.handle.is_invalid()
        }
    }

    impl Drop for TrayHicon {
        fn drop(&mut self) {
            if !self.handle.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(self.handle);
                }
            }
        }
    }

    fn build_dib_header(width: u32, height: u32) -> BITMAPV5HEADER {
        BITMAPV5HEADER {
            bV5Size: size_of::<BITMAPV5HEADER>() as u32,
            bV5Width: width as i32,
            bV5Height: -(height as i32),
            bV5Planes: COLOR_PLANES,
            bV5BitCount: BITS_PER_PIXEL,
            bV5Compression: BI_BITFIELDS,
            bV5RedMask: MASK_RED,
            bV5GreenMask: MASK_GREEN,
            bV5BlueMask: MASK_BLUE,
            bV5AlphaMask: MASK_ALPHA,
            ..Default::default()
        }
    }

    fn create_argb_dib(rgba: &[u8], width: u32, height: u32) -> Result<HBITMAP, String> {
        let header = build_dib_header(width, height);
        let mut bits: *mut c_void = null_mut();
        let bitmap = unsafe {
            let hdc = GetDC(HWND::default());
            let res = CreateDIBSection(
                hdc,
                (&header as *const BITMAPV5HEADER).cast::<BITMAPINFO>(),
                DIB_RGB_COLORS,
                &mut bits,
                HANDLE::default(),
                0,
            );
            let _ = ReleaseDC(HWND::default(), hdc);
            res.map_err(|err| err.to_string())?
        };
        if bitmap.is_invalid() || bits.is_null() {
            if !bitmap.is_invalid() {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(bitmap.0));
                }
            }
            return Err("CreateDIBSection returned null buffer".into());
        }
        unsafe {
            let dst = std::slice::from_raw_parts_mut(bits.cast::<u8>(), rgba.len());
            copy_rgba_to_bgra(rgba, dst);
        }
        Ok(bitmap)
    }

    fn copy_rgba_to_bgra(rgba: &[u8], bgra: &mut [u8]) {
        let (src_chunks, _) = rgba.as_chunks::<RGBA_BYTES_PER_PIXEL>();
        let (dst_chunks, _) = bgra.as_chunks_mut::<RGBA_BYTES_PER_PIXEL>();
        for (src, dst) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
    }

    fn create_monochrome_mask(width: u32, height: u32) -> Result<HBITMAP, String> {
        let mask = unsafe { CreateBitmap(width as i32, height as i32, MONO_PLANES, MONO_BPP, None) };
        if mask.is_invalid() {
            return Err("CreateBitmap mask failed".into());
        }
        Ok(mask)
    }
}

#[cfg(windows)]
pub use win32_icon::TrayHicon;

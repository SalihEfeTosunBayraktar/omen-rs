// Çok çözünürlüklü Windows .ico ve PNG önizleme kodlayıcısı / Multi-resolution .ico and PNG encoder

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};

use crate::config::theme::ThemeConfig;
use crate::ui::window_icon::build_window_icon_rgba;

pub const STANDARD_ICO_SIZES: [u32; 5] = [16, 32, 48, 64, 256];
pub const PREVIEW_ICON_SIZE: u32 = 256;

const ICO_HEADER_LEN: usize = 6;
const ICO_DIR_ENTRY_LEN: usize = 16;
const ICO_RESERVED_ZERO: u16 = 0;
const ICO_TYPE_ICON: u16 = 1;
const ICO_DIM_256_PX: u32 = 256;
const ICO_DIM_256_BYTE: u8 = 0;
const ICO_COLOR_COUNT_TRUECOLOR: u8 = 0;
const ICO_ENTRY_RESERVED: u8 = 0;
const ICON_PLANES: u16 = 1;
const ICON_BPP: u16 = 32;
const DIB_HEADER_SIZE: u32 = 40;
const DIB_COMPRESSION_RGB: u32 = 0;
const DIB_HEIGHT_MULTIPLIER: i32 = 2;
const RGBA_BYTES_PER_PIXEL: usize = 4;
const BITS_PER_BYTE: usize = 8;
const AND_MASK_ROW_ALIGN_BITS: usize = 32;
const AND_MASK_ROW_ALIGN_BYTES: usize = 4;
const PNG_ENCODE_THRESHOLD_PX: u32 = 256;

// Varsayılan tema paletinden çok çözünürlüklü .ico üretir / Encodes multi-resolution .ico from theme
pub fn encode_theme_ico(theme: &ThemeConfig, sizes: &[u32]) -> Result<Vec<u8>, String> {
    if sizes.is_empty() {
        return Err("ico size list cannot be empty".into());
    }
    let count = u16::try_from(sizes.len())
        .map_err(|_| "ico size list exceeds u16::MAX".to_string())?;
    let mut payloads = Vec::with_capacity(sizes.len());
    for &size in sizes {
        payloads.push((size, encode_single_icon_frame(theme, size)?));
    }
    assemble_ico_container(count, &payloads)
}

// RGBA piksel tamponunu kayıpsız PNG baytlarına çevirir / Encodes RGBA buffer into lossless PNG bytes
pub fn encode_png_rgba(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGBA_BYTES_PER_PIXEL))
        .ok_or_else(|| "png pixel buffer size overflow".to_string())?;
    if width == 0 || height == 0 || rgba.len() != expected {
        return Err("invalid RGBA dimensions for PNG encoding".into());
    }
    let mut out = Vec::new();
    let encoder = PngEncoder::new(&mut out);
    encoder
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|err| format!("png encoding failed: {err}"))?;
    Ok(out)
}

fn encode_single_icon_frame(theme: &ThemeConfig, size: u32) -> Result<Vec<u8>, String> {
    if size == 0 || size > ICO_DIM_256_PX {
        return Err(format!("ico frame size out of range (1..=256): {size}"));
    }
    let rgba = build_window_icon_rgba(theme, size);
    // 256px girdisi boyut tasarrufu için PNG, 16-64px evrensel uyumluluk için 32-bit DIB / PNG at 256px, DIB below
    if size >= PNG_ENCODE_THRESHOLD_PX {
        encode_png_rgba(&rgba, size, size)
    } else {
        encode_ico_dib(&rgba, size)
    }
}

fn assemble_ico_container(count: u16, payloads: &[(u32, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let header_bytes = ICO_HEADER_LEN + payloads.len() * ICO_DIR_ENTRY_LEN;
    let total_payload: usize = payloads.iter().map(|(_, data)| data.len()).sum();
    let mut out = Vec::with_capacity(header_bytes + total_payload);
    out.extend_from_slice(&ICO_RESERVED_ZERO.to_le_bytes());
    out.extend_from_slice(&ICO_TYPE_ICON.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut next_offset = u32::try_from(header_bytes)
        .map_err(|_| "ico header offset overflow".to_string())?;
    for (size, data) in payloads {
        let len = u32::try_from(data.len())
            .map_err(|_| "ico frame payload exceeds u32::MAX".to_string())?;
        write_ico_dir_entry(&mut out, *size, len, next_offset)?;
        next_offset = next_offset
            .checked_add(len)
            .ok_or_else(|| "ico offset overflow".to_string())?;
    }
    for (_, data) in payloads {
        out.extend_from_slice(data);
    }
    Ok(out)
}

fn write_ico_dir_entry(
    out: &mut Vec<u8>,
    size: u32,
    payload_len: u32,
    offset: u32,
) -> Result<(), String> {
    let dim_byte = if size == ICO_DIM_256_PX {
        ICO_DIM_256_BYTE
    } else {
        u8::try_from(size).map_err(|_| format!("invalid ico dimension: {size}"))?
    };
    out.push(dim_byte);
    out.push(dim_byte);
    out.push(ICO_COLOR_COUNT_TRUECOLOR);
    out.push(ICO_ENTRY_RESERVED);
    out.extend_from_slice(&ICON_PLANES.to_le_bytes());
    out.extend_from_slice(&ICON_BPP.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    Ok(())
}

// 32-bit BGRA XOR maskesi + 1-bpp AND maskeli Win32 DIB girdisi / 32-bit BGRA + 1-bpp AND mask DIB
fn encode_ico_dib(rgba: &[u8], size: u32) -> Result<Vec<u8>, String> {
    let dim = size as usize;
    let color_bytes = dim * dim * RGBA_BYTES_PER_PIXEL;
    if rgba.len() != color_bytes {
        return Err("rgba length mismatch for ico DIB".into());
    }
    let mask_row_bytes =
        dim.div_ceil(AND_MASK_ROW_ALIGN_BITS) * AND_MASK_ROW_ALIGN_BYTES;
    let mask_bytes = mask_row_bytes * dim;
    let image_size = u32::try_from(color_bytes + mask_bytes)
        .map_err(|_| "ico DIB image size overflow".to_string())?;

    let mut out = Vec::with_capacity(DIB_HEADER_SIZE as usize + color_bytes + mask_bytes);
    write_dib_header(&mut out, size, image_size)?;
    write_bottom_up_bgra(&mut out, rgba, dim);
    write_bottom_up_and_mask(&mut out, rgba, dim, mask_row_bytes);
    Ok(out)
}

fn write_dib_header(out: &mut Vec<u8>, size: u32, image_size: u32) -> Result<(), String> {
    let width_i32 = i32::try_from(size).map_err(|_| "dib width overflow".to_string())?;
    let doubled_height = width_i32
        .checked_mul(DIB_HEIGHT_MULTIPLIER)
        .ok_or_else(|| "dib height overflow".to_string())?;
    out.extend_from_slice(&DIB_HEADER_SIZE.to_le_bytes());
    out.extend_from_slice(&width_i32.to_le_bytes());
    out.extend_from_slice(&doubled_height.to_le_bytes());
    out.extend_from_slice(&ICON_PLANES.to_le_bytes());
    out.extend_from_slice(&ICON_BPP.to_le_bytes());
    out.extend_from_slice(&DIB_COMPRESSION_RGB.to_le_bytes());
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    Ok(())
}

fn write_bottom_up_bgra(out: &mut Vec<u8>, rgba: &[u8], dim: usize) {
    for row in (0..dim).rev() {
        let row_start = row * dim * RGBA_BYTES_PER_PIXEL;
        for col in 0..dim {
            let idx = row_start + col * RGBA_BYTES_PER_PIXEL;
            out.push(rgba[idx + 2]);
            out.push(rgba[idx + 1]);
            out.push(rgba[idx]);
            out.push(rgba[idx + 3]);
        }
    }
}

fn write_bottom_up_and_mask(out: &mut Vec<u8>, rgba: &[u8], dim: usize, row_bytes: usize) {
    let mut row_buf = vec![0u8; row_bytes];
    for row in (0..dim).rev() {
        row_buf.fill(0);
        let row_start = row * dim * RGBA_BYTES_PER_PIXEL;
        for col in 0..dim {
            let alpha = rgba[row_start + col * RGBA_BYTES_PER_PIXEL + 3];
            if alpha == 0 {
                let byte_idx = col / BITS_PER_BYTE;
                let bit_mask = 0x80u8 >> (col % BITS_PER_BYTE);
                row_buf[byte_idx] |= bit_mask;
            }
        }
        out.extend_from_slice(&row_buf);
    }
}

// Regenerates assets/omen-rs.ico (multi-resolution, PNG entries) and assets/logo.png from the emblem
// Run: cargo run --example generate_icon

use std::io::Cursor;
use std::path::PathBuf;
use std::process::ExitCode;

use image::{ImageFormat, RgbaImage};
use omen_rs::config::ConfigLoader;
use omen_rs::ui::color::Rgba;
use omen_rs::ui::emblem::tile_rgba;

const ICO_SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
const LOGO_SIZE: u32 = 256;

fn main() -> ExitCode {
    match generate() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("icon generation error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn generate() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let bundle = ConfigLoader::load_from_dir(&root.join("config")).map_err(|e| e.to_string())?;
    let palette = bundle.theme.default_palette();
    let (tile, accent) = (Rgba::from_hex(&palette.card), Rgba::from_hex(&palette.primary));
    let png = |size: u32| encode_png(size, tile_rgba(size as usize, tile, accent));
    let entries = ICO_SIZES.iter().map(|s| png(*s).map(|bytes| (*s, bytes))).collect::<Result<Vec<_>, _>>()?;
    std::fs::write(root.join("assets/omen-rs.ico"), encode_ico(&entries)).map_err(|e| e.to_string())?;
    std::fs::write(root.join("assets/logo.png"), png(LOGO_SIZE)?).map_err(|e| e.to_string())?;
    println!("wrote assets/omen-rs.ico ({} sizes) and assets/logo.png", entries.len());
    Ok(())
}

fn encode_png(size: u32, rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    let img = RgbaImage::from_raw(size, size, rgba).ok_or("raster size mismatch")?;
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

// ICONDIR + ICONDIRENTRY table followed by PNG-compressed images (Vista+ format)
fn encode_ico(entries: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * entries.len() as u32;
    for (size, data) in entries {
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in entries {
        out.extend_from_slice(data);
    }
    out
}

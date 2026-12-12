// Çok çözünürlüklü Omen-RS .ico ve 256px PNG önizleme üreticisi / Multi-res .ico and PNG preview generator

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use omen_rs::config::ConfigLoader;
use omen_rs::ui::ico_encoder::{
    encode_png_rgba, encode_theme_ico, PREVIEW_ICON_SIZE, STANDARD_ICO_SIZES,
};
use omen_rs::ui::window_icon::build_window_icon_rgba;

const CONFIG_DIR_REL: &str = "config";
const ICO_OUTPUT_REL: &str = "assets/icon/omen-rs.ico";
const PREVIEW_OUTPUT_REL: &str = "tools/out/omen_rs_icon_preview.png";

fn main() -> ExitCode {
    match generate_icon_assets() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("icon generation error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn generate_icon_assets() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let bundle = ConfigLoader::load_from_dir(&root.join(CONFIG_DIR_REL))
        .map_err(|err| format!("failed to load config: {err}"))?;
    let ico_bytes = encode_theme_ico(&bundle.theme, &STANDARD_ICO_SIZES)?;
    let ico_path = root.join(ICO_OUTPUT_REL);
    write_with_parents(&ico_path, &ico_bytes)?;

    let preview_rgba = build_window_icon_rgba(&bundle.theme, PREVIEW_ICON_SIZE);
    let preview_png = encode_png_rgba(&preview_rgba, PREVIEW_ICON_SIZE, PREVIEW_ICON_SIZE)?;
    let preview_path = root.join(PREVIEW_OUTPUT_REL);
    write_with_parents(&preview_path, &preview_png)?;

    println!(
        "generated {} ({} bytes) and {} ({} bytes)",
        ico_path.display(),
        ico_bytes.len(),
        preview_path.display(),
        preview_png.len()
    );
    Ok(())
}

fn write_with_parents(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    fs::write(path, bytes)
        .map_err(|err| format!("failed to write {}: {err}", path.display()))
}

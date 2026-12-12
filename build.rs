// Windows ikilisine çok çözünürlüklü .ico kaynağını gömer / Embeds multi-res .ico into Windows exe

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

#[path = "src/ui/win32_res.rs"]
mod win32_res;

const ICON_REL_PATH: &str = "assets/icon/omen-rs.ico";
const MANIFEST_REL_PATH: &str = "assets/icon/omen-rs.manifest";
const RES_CODEC_REL_PATH: &str = "src/ui/win32_res.rs";
const BUILD_SCRIPT_REL_PATH: &str = "build.rs";
const RES_OUTPUT_FILENAME: &str = "omen-rs.res";
const TARGET_BIN_NAME: &str = "omen-rs";
const FEATURE_REQUIRE_ADMIN_ENV: &str = "CARGO_FEATURE_REQUIRE_ADMIN";
const MSVC_DISABLE_AUTO_MANIFEST_ARG: &str = "/MANIFEST:NO";
const WINDOWS_OS: &str = "windows";
const MSVC_ENV: &str = "msvc";

fn main() -> ExitCode {
    println!("cargo:rerun-if-changed={ICON_REL_PATH}");
    println!("cargo:rerun-if-changed={MANIFEST_REL_PATH}");
    println!("cargo:rerun-if-changed={RES_CODEC_REL_PATH}");
    println!("cargo:rerun-if-changed={BUILD_SCRIPT_REL_PATH}");

    match emit_windows_resources() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("omen-rs build script error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn emit_windows_resources() -> Result<(), String> {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != WINDOWS_OS || target_env != MSVC_ENV {
        return Ok(());
    }
    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR")
            .map_err(|err| format!("missing CARGO_MANIFEST_DIR: {err}"))?,
    );
    let out_dir =
        PathBuf::from(env::var("OUT_DIR").map_err(|err| format!("missing OUT_DIR: {err}"))?);

    let ico_path = manifest_dir.join(ICON_REL_PATH);
    let ico_bytes = fs::read(&ico_path)
        .map_err(|err| format!("failed to read {}: {err}", ico_path.display()))?;
    let embed_admin = env::var_os(FEATURE_REQUIRE_ADMIN_ENV).is_some();
    let manifest_bytes = read_optional_manifest(&manifest_dir, embed_admin)?;
    let res_bytes = match manifest_bytes.as_deref() {
        Some(xml) => win32_res::encode_ico_and_manifest_to_res(&ico_bytes, Some(xml))?,
        None => win32_res::encode_ico_to_res(&ico_bytes)?,
    };

    let res_path = out_dir.join(RES_OUTPUT_FILENAME);
    fs::write(&res_path, &res_bytes)
        .map_err(|err| format!("failed to write {}: {err}", res_path.display()))?;

    // Yalnızca omen-rs ikilisine bağlanır; test ikilileri etkilenmez / Scoped to omen-rs binary only
    println!("cargo:rustc-link-arg-bin={TARGET_BIN_NAME}={}", res_path.display());
    if embed_admin {
        println!("cargo:rustc-link-arg-bin={TARGET_BIN_NAME}={MSVC_DISABLE_AUTO_MANIFEST_ARG}");
    }
    Ok(())
}

fn read_optional_manifest(manifest_dir: &std::path::Path, enabled: bool) -> Result<Option<Vec<u8>>, String> {
    if !enabled {
        return Ok(None);
    }
    let path = manifest_dir.join(MANIFEST_REL_PATH);
    let bytes = fs::read(&path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    Ok(Some(bytes))
}

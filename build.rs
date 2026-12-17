//! Embeds Windows executable resources (multi-resolution .ico, version metadata, manifest).

const ICON_PATH: &str = "assets/omen-rs.ico";
const MANIFEST_PATH: &str = "assets/omen-rs.manifest";
const BIN_NAME: &str = "omen-rs";
const PRODUCT_NAME: &str = "omen-rs";
const FILE_DESCRIPTION: &str = "HP Victus / OMEN fan controller and hardware monitor";
const ADMIN_LEVEL: &str = "requireAdministrator";
const INVOKER_LEVEL: &str = "asInvoker";

fn main() {
    // Only Windows targets carry the icon, manifest and version resources
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed={ICON_PATH}");
    println!("cargo:rerun-if-changed={MANIFEST_PATH}");
    embed_windows_resources();
}

#[cfg(windows)]
fn embed_windows_resources() {
    let manifest = match std::fs::read_to_string(MANIFEST_PATH) {
        Ok(text) => text,
        Err(err) => panic!("failed to read {MANIFEST_PATH}: {err}"),
    };
    // Without the `require-admin` feature the binary runs as invoker (tests, CI, previews)
    let manifest = if std::env::var_os("CARGO_FEATURE_REQUIRE_ADMIN").is_some() {
        manifest
    } else {
        manifest.replace(ADMIN_LEVEL, INVOKER_LEVEL)
    };
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON_PATH);
    resource.set("ProductName", PRODUCT_NAME);
    resource.set("FileDescription", FILE_DESCRIPTION);
    resource.set_manifest(&manifest);
    if let Err(err) = resource.compile_for(BIN_NAME) {
        panic!("failed to compile Windows resources: {err}");
    }
    // The manifest is embedded as a resource; stop the linker from adding a second one
    println!("cargo:rustc-link-arg-bin={BIN_NAME}=/MANIFEST:NO");
}

#[cfg(not(windows))]
fn embed_windows_resources() {}

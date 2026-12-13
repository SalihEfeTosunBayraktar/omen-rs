#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

const PROBE_CPU_WARMUP_MS: u64 = 120;

use omen_rs::config::{ConfigBundle, ConfigLoader, UserSettings};
use omen_rs::hardware::{
    BiosTransport, ProcessCoexistenceDetector, SystemTelemetryProvider, WindowsWmiBios,
};
use omen_rs::service::{format_probe_report, run_boot_safe_live, MonitorService};
use omen_rs::ui::actions::{NavTab, ScreenshotPreviewMode};
use omen_rs::ui::{launch_gui, resolve_start_minimized, GuiLaunchOptions};

// Uygulama kompozisyon kökü / Composition root dispatching GUI, --probe, --screenshot, or --help
fn main() -> ExitCode {
    let mut bundle = match ConfigLoader::load_default() {
        Ok(cfg) => cfg,
        Err(err) => {
            attach_parent_console();
            eprintln!("config error: {err}");
            return ExitCode::FAILURE;
        }
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let lang = flag_value(&args, &bundle.app.app.cli_lang_flag)
        .unwrap_or_else(|| bundle.user_settings.language.clone());
    if args.iter().any(|arg| arg == &bundle.app.app.cli_help_flag) {
        attach_parent_console();
        print_help(&bundle, &lang);
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == &bundle.app.app.cli_probe_flag) {
        attach_parent_console();
        run_probe(&bundle, &lang);
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == &bundle.app.app.cli_boot_safe_flag) {
        return run_boot_safe_cli(&bundle);
    }
    let launch = parse_launch_options(&args, &mut bundle, lang);
    match launch_gui(bundle, launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            attach_parent_console();
            eprintln!("gui error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn parse_launch_options(
    args: &[String],
    bundle: &mut ConfigBundle,
    lang: String,
) -> GuiLaunchOptions {
    let meta = bundle.app.app.clone();
    let screenshot_path = flag_value(args, &meta.cli_screenshot_flag).map(PathBuf::from);
    if screenshot_path.is_some() {
        // Ekran görüntüsünde yerel kullanıcı profili veya kişisel ayar sızıntısını önler / Clean defaults
        bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    }
    bundle.user_settings.language = lang;
    if let Some(theme_override) = flag_value(args, &meta.cli_theme_flag) {
        bundle.user_settings.theme = theme_override;
    }
    let (initial_tab, screenshot_preview) = parse_tab_launch(args, &meta, screenshot_path.is_some());
    let start_minimized = resolve_start_minimized(
        args.iter().any(|arg| arg == &meta.cli_minimized_flag),
        args.iter().any(|arg| arg == &meta.cli_show_flag),
        bundle.user_settings.start_minimized,
        screenshot_path.is_some(),
    );
    GuiLaunchOptions { screenshot_path, initial_tab, screenshot_preview, start_minimized }
}

fn parse_tab_launch(
    args: &[String],
    meta: &omen_rs::config::app_config::AppMetadata,
    is_screenshot: bool,
) -> (Option<NavTab>, Option<ScreenshotPreviewMode>) {
    let tab_flag = flag_value(args, &meta.cli_tab_flag);
    let initial_tab = tab_flag.as_deref().and_then(|v| NavTab::from_cli_name(v, meta));
    let preview = is_screenshot
        .then(|| tab_flag.as_deref().and_then(|v| ScreenshotPreviewMode::from_cli_name(v, meta)))
        .flatten();
    (initial_tab, preview)
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
}

// Release GUI ikilisinde CLI komutları için üst konsola bağlanır / Attaches parent console for CLI
#[cfg(windows)]
fn attach_parent_console() {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

fn print_help(bundle: &ConfigBundle, lang: &str) {
    let keys = [
        "cli.usage_header",
        "cli.usage_gui",
        "cli.usage_probe",
        "cli.usage_lang",
        "cli.usage_theme",
        "cli.usage_tab",
        "cli.usage_screenshot",
        "cli.usage_minimized",
        "cli.usage_show",
        "cli.usage_boot_safe",
        "cli.usage_help",
    ];
    for key in keys {
        println!("{}", bundle.i18n.text(lang, key));
    }
}

fn run_boot_safe_cli(bundle: &ConfigBundle) -> ExitCode {
    match run_boot_safe_live(bundle) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            attach_parent_console();
            eprintln!("boot-safe error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_probe(bundle: &ConfigBundle, lang: &str) {
    let bios = WindowsWmiBios::new(bundle.app.wmi.clone());
    let elevated = bios.is_elevated();
    let telemetry = SystemTelemetryProvider::new(bundle.app.clone());
    // İki GetSystemTimes örneği arasında ölçülebilir aralık bırakır / Ensures non-zero CPU delta
    thread::sleep(Duration::from_millis(PROBE_CPU_WARMUP_MS));
    let coexistence = ProcessCoexistenceDetector::new(bundle.app.coexistence.clone());
    let mut service = MonitorService::new(
        bios,
        telemetry,
        coexistence,
        bundle.app.clone(),
        true,
    );
    let snapshot = service.sample(Instant::now());
    let report = format_probe_report(&snapshot, &bundle.i18n, lang, elevated);
    println!("{report}");
}

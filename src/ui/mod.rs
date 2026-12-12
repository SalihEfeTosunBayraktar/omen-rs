// Yerel egui/eframe masaüstü arayüz katmanı / Native egui/eframe desktop UI layer
pub mod actions;
pub mod app;
pub mod app_actions;
pub mod autostart_state;
pub mod chart_widget;
pub mod coexistence_table;
pub mod coexistence_view;
pub mod color_utils;
pub mod curve_canvas;
pub mod curve_editor;
pub mod curve_painter;
pub mod dashboard_panels;
pub mod dashboard_view;
pub mod guard_banner;
pub mod header;
pub mod ico_encoder;
pub mod icons;
pub mod profile_bar;
pub mod profile_state;
pub mod screenshot;
pub mod settings_state;
pub mod settings_view;
pub mod sidebar;
pub mod state;
pub mod theme_bridge;
pub mod theme_picker;
pub mod thermal_banners;
pub mod thermal_controls;
pub mod thermal_extras;
pub mod thermal_view;
pub mod tray;
pub mod tray_bridge;
pub mod tray_icon;
pub mod tray_tooltip;
pub(crate) mod tray_visibility;
#[cfg(windows)]
pub mod tray_win32;
#[cfg(windows)]
pub(crate) mod tray_win32_menu;
#[cfg(windows)]
pub(crate) mod tray_win32_notify;
#[cfg(windows)]
pub mod tray_win32_wake;
pub mod widgets;
pub mod win32_res;
pub mod window_chrome;
pub mod window_icon;
pub mod worker;
pub mod worker_coexistence;
pub mod worker_curve;
pub mod worker_guard;
pub mod worker_handle;
pub mod worker_protocol;
pub mod worker_startup;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily, ViewportBuilder};

use crate::config::ConfigBundle;
use crate::ui::actions::NavTab;
use crate::ui::app::OmenApp;
use crate::ui::window_icon::build_window_icon;

const SYSTEM_SANS_FONT_KEY: &str = "windows_segoe_ui";
const SYSTEM_MONO_FONT_KEY: &str = "windows_consolas";

// Masaüstü pencere başlatma seçenekleri / Desktop GUI launch options
#[derive(Debug, Default, Clone)]
pub struct LaunchOptions {
    pub screenshot_path: Option<PathBuf>,
    pub initial_tab: Option<NavTab>,
    pub start_minimized: bool,
}

pub type GuiLaunchOptions = LaunchOptions;

// Komut satırı ve kullanıcı ayarına göre etkin gizli başlatma kararını verir / Resolves effective minimized start
pub fn resolve_start_minimized(
    cli_minimized: bool,
    cli_show: bool,
    user_setting: bool,
    screenshot_mode: bool,
) -> bool {
    if screenshot_mode || cli_show {
        return false;
    }
    if cli_minimized {
        return true;
    }
    user_setting
}

// Açılışta pencerenin gizli başlatılıp başlatılmayacağını belirler / Pure initial hidden-launch rule
pub fn should_start_hidden(
    start_minimized: bool,
    screenshot_mode: bool,
    tray_registered: bool,
) -> bool {
    start_minimized && !screenshot_mode && tray_registered
}

// Masaüstü arayüz penceresini başlatır / Launches the native eframe desktop window
pub fn launch_gui(bundle: ConfigBundle, launch: LaunchOptions) -> Result<(), eframe::Error> {
    let layout = &bundle.theme.layout;
    let title = bundle
        .i18n
        .text(&bundle.user_settings.language, "app.title")
        .to_string();
    let icon = build_window_icon(&bundle.theme);
    let start_hidden = launch.start_minimized && launch.screenshot_path.is_none();
    let mut viewport = ViewportBuilder::default()
        .with_decorations(false)
        .with_resizable(true)
        .with_title(title)
        .with_icon(Arc::new(icon))
        .with_inner_size([layout.window_width, layout.window_height])
        .with_min_inner_size([layout.min_window_width, layout.min_window_height]);
    if start_hidden {
        viewport = viewport.with_visible(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        vsync: true,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        dithering: false,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        &bundle.app.app.name.clone(),
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            install_system_fonts(&cc.egui_ctx, &bundle);
            Ok(Box::new(OmenApp::new(bundle, &cc.egui_ctx, launch)))
        }),
    )
}

// Sistem yazı tipleri yüklenince gömülü yedek yazı tiplerini atlayarak bellek tasarrufu sağlar / Minimal font init
fn install_system_fonts(ctx: &egui::Context, bundle: &ConfigBundle) {
    let sans = fs::read(&bundle.app.app.windows_font_path).ok();
    let mono = fs::read(&bundle.app.app.windows_mono_font_path).ok();
    let mut fonts = if sans.is_some() && mono.is_some() {
        FontDefinitions::empty()
    } else {
        FontDefinitions::default()
    };
    let mut changed = false;
    if let Some(bytes) = sans {
        register_font(&mut fonts, SYSTEM_SANS_FONT_KEY, FontFamily::Proportional, bytes);
        changed = true;
    }
    if let Some(bytes) = mono {
        register_font(&mut fonts, SYSTEM_MONO_FONT_KEY, FontFamily::Monospace, bytes);
        changed = true;
    } else if changed {
        // Consolas eksikse sabit genişlikli metinleri Segoe UI'a yönlendir / Fallback mono to Segoe UI
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, SYSTEM_SANS_FONT_KEY.to_string());
    }
    if changed {
        ctx.set_fonts(fonts);
    }
}

fn register_font(fonts: &mut FontDefinitions, key: &str, family: FontFamily, bytes: Vec<u8>) {
    fonts.font_data.insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
    fonts.families.entry(family).or_default().insert(0, key.to_string());
}

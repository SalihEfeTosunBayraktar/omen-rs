// Yerel egui/eframe tepsi açılır penceresi arayüz katmanı / Native egui/eframe tray flyout UI layer
pub mod actions;
pub mod app;
pub mod app_actions;
pub mod autostart_state;
pub mod color_utils;
pub mod curve_canvas;
pub mod curve_painter;
pub mod flyout_curve;
pub mod flyout_dismiss;
pub mod flyout_footer;
pub mod flyout_geometry;
pub mod flyout_header;
pub mod flyout_main;
pub mod flyout_manual;
pub mod flyout_ogh;
pub mod flyout_settings;
pub(crate) mod flyout_shell;
pub mod flyout_telemetry;
pub mod flyout_win32;
pub mod guard_banner;
pub mod hide_settle;
pub mod ico_encoder;
pub mod icons;
pub mod profile_bar;
pub mod profile_state;
pub mod screenshot;
pub mod settings_state;
pub mod state;
pub mod theme_bridge;
pub mod theme_picker;
pub mod thermal_banners;
pub mod toggle_widget;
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
use crate::model::hardware::FanMode;
use crate::ui::actions::{NavTab, ScreenshotPreviewMode};
use crate::ui::app::OmenApp;
pub use crate::ui::flyout_geometry::target_flyout_size;
use crate::ui::window_icon::build_window_icon;

const SYSTEM_SANS_FONT_KEY: &str = "windows_segoe_ui";
const SYSTEM_MONO_FONT_KEY: &str = "windows_consolas";

// Masaüstü açılır pencere başlatma seçenekleri / Desktop flyout launch options
#[derive(Debug, Default, Clone)]
pub struct LaunchOptions {
    pub screenshot_path: Option<PathBuf>,
    pub initial_tab: Option<NavTab>,
    pub screenshot_preview: Option<ScreenshotPreviewMode>,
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

// Masaüstü arayüz penceresini başlatır / Launches the native eframe tray flyout window
pub fn launch_gui(bundle: ConfigBundle, launch: LaunchOptions) -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: build_viewport(&bundle, &launch),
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

fn build_viewport(bundle: &ConfigBundle, launch: &LaunchOptions) -> ViewportBuilder {
    let layout = &bundle.theme.layout;
    let title = bundle
        .i18n
        .text(&bundle.user_settings.language, "app.title")
        .to_string();
    let icon = build_window_icon(&bundle.theme);
    let screenshot_mode = launch.screenshot_path.is_some();
    let start_hidden = launch.start_minimized && !screenshot_mode;
    let init_tab = launch.initial_tab.unwrap_or(NavTab::Main);
    let init_mode = launch
        .screenshot_preview
        .filter(|_| screenshot_mode)
        .map_or(FanMode::Auto, ScreenshotPreviewMode::to_fan_mode);
    let init_curve_expanded = if screenshot_mode
        && launch.screenshot_preview == Some(ScreenshotPreviewMode::Curve)
    {
        true
    } else {
        bundle.user_settings.curve_chart_expanded
    };
    let (init_w, init_h) = target_flyout_size(init_tab, init_mode, init_curve_expanded, false, layout);
    let mut viewport = ViewportBuilder::default()
        .with_decorations(false)
        .with_resizable(false)
        .with_title(title)
        .with_icon(Arc::new(icon))
        .with_inner_size([init_w, init_h]);
    if !screenshot_mode {
        viewport = viewport.with_always_on_top().with_taskbar(false);
    }
    if start_hidden {
        viewport = viewport.with_visible(false);
    }
    viewport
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
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, SYSTEM_SANS_FONT_KEY.to_string());
    }
    if changed {
        ctx.set_fonts(fonts);
    }
}

fn register_font(fonts: &mut FontDefinitions, key: &str, family: FontFamily, bytes: Vec<u8>) {
    fonts
        .font_data
        .insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
    fonts
        .families
        .entry(family)
        .or_default()
        .insert(0, key.to_string());
}

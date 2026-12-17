// Merkezi yapılandırma katmanı / Centralized configuration layer
pub mod app_config;
pub mod autostart_config;
pub mod fan_curve_config;
pub mod i18n;
pub mod keyboard_config;
pub mod loader;
pub mod shell_config;
pub mod theme;
pub mod theme_tokens;
pub mod user_settings;
pub mod wmi_config;

pub use app_config::{AppConfig, ThermalGuardConfig};
pub use autostart_config::AutostartConfig;
pub use fan_curve_config::FanCurveSection;
pub use i18n::I18nCatalog;
pub use keyboard_config::{KeyboardConfig, KeyboardSettings};
pub use loader::{ConfigBundle, ConfigLoader};
pub use shell_config::ShellConfig;
pub use theme::{FontTokens, LayoutTokens, ThemeConfig, ThemePalette};
pub use user_settings::UserSettings;
pub use wmi_config::WmiConfig;

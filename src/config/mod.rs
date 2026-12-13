// Merkezi yapılandırma katmanı / Centralized configuration layer
pub mod app_config;
pub mod autostart_config;
pub mod fan_curve_config;
pub mod flyout_config;
pub mod i18n;
pub mod loader;
pub mod memory_config;
pub mod theme;
pub mod theme_tokens;
pub mod user_settings;
pub mod wmi_config;

pub use app_config::{AppConfig, ThermalGuardConfig};
pub use autostart_config::AutostartConfig;
pub use fan_curve_config::FanCurveSection;
pub use flyout_config::FlyoutConfig;
pub use i18n::I18nCatalog;
pub use loader::{ConfigBundle, ConfigLoader};
pub use memory_config::MemoryConfig;
pub use theme::{ThemeConfig, ThemePalette};
pub use user_settings::UserSettings;
pub use wmi_config::WmiConfig;

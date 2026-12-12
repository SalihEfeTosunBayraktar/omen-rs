use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{AppConfig, I18nCatalog, ThemeConfig, UserSettings};
use crate::model::error::ConfigError;

// Önyükleme sabitleri / Bootstrap config directory and root file names
const CONFIG_DIR_NAME: &str = "config";
const APP_CONFIG_FILE: &str = "app.toml";
const MAX_ANCESTOR_WALK: usize = 4;

// Yüklenmiş tüm yapılandırma paketini taşır / Holds all loaded and validated config assets
#[derive(Debug, Clone)]
pub struct ConfigBundle {
    pub config_dir: PathBuf,
    pub app: AppConfig,
    pub i18n: I18nCatalog,
    pub theme: ThemeConfig,
    pub user_settings: UserSettings,
}

impl ConfigBundle {
    // Kullanıcı ayarları dosya yolunu hesaplar / Computes full path for persisted user settings
    pub fn user_settings_path(&self) -> PathBuf {
        self.config_dir.join(&self.app.app.user_settings_file)
    }

    // Güncel kullanıcı ayarlarını diske yazar / Persists current user settings to disk
    pub fn save_user_settings(&self) -> Result<(), ConfigError> {
        self.user_settings
            .save(&self.user_settings_path(), &self.app)
    }
}

// Yapılandırma dosyalarını bulan ve doğrulayan yükleyici / Discovers and loads config assets
pub struct ConfigLoader;

impl ConfigLoader {
    // Çalışma dizini veya ikili dosya konumundan config klasörünü bulup yükler / Resolves and loads config bundle
    pub fn load_default() -> Result<ConfigBundle, ConfigError> {
        let dir = Self::resolve_config_dir()?;
        Self::load_from_dir(&dir)
    }

    // Belirtilen klasörden tüm yapılandırmaları yükler ve doğrular / Loads and validates all configs from directory
    pub fn load_from_dir(config_dir: &Path) -> Result<ConfigBundle, ConfigError> {
        let app_path = config_dir.join(APP_CONFIG_FILE);
        let app: AppConfig = read_toml(&app_path)?;
        app.validate()?;

        let i18n_path = config_dir.join(&app.app.i18n_file);
        let i18n: I18nCatalog = read_json(&i18n_path)?;
        i18n.validate()?;

        let theme_path = config_dir.join(&app.app.theme_file);
        let theme: ThemeConfig = read_json(&theme_path)?;
        theme.validate()?;

        let settings_path = config_dir.join(&app.app.user_settings_file);
        let user_settings = UserSettings::load_or_default(&settings_path, &app)?;

        Ok(ConfigBundle {
            config_dir: config_dir.to_path_buf(),
            app,
            i18n,
            theme,
            user_settings,
        })
    }

    // İkili dosya ve çalışma dizini üstlerinde config/ arar / Searches exe dir and cwd ancestors for config/
    pub fn resolve_config_dir() -> Result<PathBuf, ConfigError> {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(found) = search_ancestors(exe_path.parent()) {
                return Ok(found);
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            if let Some(found) = search_ancestors(Some(cwd.as_path())) {
                return Ok(found);
            }
        }
        Err(ConfigError::DirectoryNotFound(CONFIG_DIR_NAME.to_string()))
    }
}

fn search_ancestors(start: Option<&Path>) -> Option<PathBuf> {
    let mut current = start;
    for _ in 0..MAX_ANCESTOR_WALK {
        let dir = current?;
        let candidate = dir.join(CONFIG_DIR_NAME);
        if candidate.join(APP_CONFIG_FILE).is_file() {
            return Some(candidate);
        }
        current = dir.parent();
    }
    None
}

fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, ConfigError> {
    let raw = fs::read_to_string(path).map_err(|source| ConfigError::Io {
        path: path.display().to_string(),
        source,
    })?;
    toml::from_str(&raw).map_err(|source| ConfigError::TomlParse {
        path: path.display().to_string(),
        source,
    })
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, ConfigError> {
    let raw = fs::read_to_string(path).map_err(|source| ConfigError::Io {
        path: path.display().to_string(),
        source,
    })?;
    serde_json::from_str(&raw).map_err(|source| ConfigError::JsonParse {
        path: path.display().to_string(),
        source,
    })
}

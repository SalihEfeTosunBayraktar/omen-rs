use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub use crate::config::theme_tokens::{
    LayoutTokens, RadiiTokens, SpacingTokens, TypographyTokens,
};
use crate::config::theme_tokens::validate_dimension_tokens;
use crate::model::error::ConfigError;

// Çoklu tema tasarım belirteçleri / Multi-theme design tokens loaded from config/theme.json
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ThemeConfig {
    pub default_theme: String,
    pub theme_order: Vec<String>,
    #[serde(default)]
    pub aliases: BTreeMap<String, String>,
    pub themes: BTreeMap<String, ThemePalette>,
    pub spacing: SpacingTokens,
    pub radii: RadiiTokens,
    pub typography: TypographyTokens,
    pub layout: LayoutTokens,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub background: String,
    pub surface: String,
    pub card: String,
    pub border: String,
    pub primary: String,
    pub secondary: String,
    pub text_primary: String,
    pub text_muted: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub chart_cpu: String,
    pub chart_gpu: String,
    pub chart_fan: String,
}

const HEX_COLOR_LEN: usize = 7;
const HEX_PREFIX: char = '#';
const THEME_I18N_PREFIX: &str = "theme.";

static FALLBACK_PALETTE: OnceLock<ThemePalette> = OnceLock::new();

impl ThemeConfig {
    // Tüm temaların, takma adların ve pozitif ölçülerin bütünlüğünü doğrular / Validates themes, aliases, and tokens
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.themes.is_empty() || self.theme_order.is_empty() {
            return Err(ConfigError::Validation("themes and theme_order cannot be empty".into()));
        }
        if !self.themes.contains_key(&self.default_theme) {
            return Err(ConfigError::Validation(format!(
                "default_theme '{}' missing in themes",
                self.default_theme
            )));
        }
        validate_theme_order(&self.theme_order, &self.themes)?;
        validate_aliases(&self.aliases, &self.themes)?;
        for palette in self.themes.values() {
            validate_palette(palette)?;
        }
        validate_dimension_tokens(&self.spacing, &self.typography, &self.layout)
    }

    // Takma adları ve büyük/küçük harf farkını çözerek kanonik tema kimliğini döndürür / Resolves aliases to canonical theme ID
    pub fn resolve_name<'a>(&'a self, theme_name: &str) -> &'a str {
        if let Some(key) = find_key_ignore_case(&self.themes, theme_name) {
            return key;
        }
        if let Some(alias_key) = find_key_ignore_case(&self.aliases, theme_name) {
            if let Some(target) = self.aliases.get(alias_key) {
                if let Some(canonical) = find_key_ignore_case(&self.themes, target) {
                    return canonical;
                }
            }
        }
        if let Some(default_key) = find_key_ignore_case(&self.themes, &self.default_theme) {
            return default_key;
        }
        self.themes.keys().next().map_or(self.default_theme.as_str(), String::as_str)
    }

    // Tema adına veya takma adına göre aktif paleti seçer / Selects palette for canonical name or legacy alias
    pub fn palette_for(&self, theme_name: &str) -> &ThemePalette {
        let resolved = self.resolve_name(theme_name);
        self.themes
            .get(resolved)
            .or_else(|| self.themes.get(&self.default_theme))
            .or_else(|| self.themes.values().next())
            .unwrap_or_else(|| FALLBACK_PALETTE.get_or_init(ThemePalette::default))
    }

    // Varsayılan temanın paletini döndürür / Returns the configured default theme palette
    pub fn default_palette(&self) -> &ThemePalette {
        self.palette_for(&self.default_theme)
    }

    // Temanın koyu olup olmadığını yapılandırmadan okur / Reports whether resolved theme is dark
    pub fn is_dark(&self, theme_name: &str) -> bool {
        self.palette_for(theme_name).is_dark
    }

    // theme_order sırasına göre sonraki temaya geçer / Cycles deterministically to next theme in theme_order
    pub fn next_theme<'a>(&'a self, current: &str) -> &'a str {
        if self.theme_order.is_empty() {
            return self.resolve_name(current);
        }
        let resolved = self.resolve_name(current);
        let next_idx = self
            .theme_order
            .iter()
            .position(|id| id == resolved)
            .map_or(0, |idx| (idx + 1) % self.theme_order.len());
        self.theme_order[next_idx].as_str()
    }

    // Tema kimliği için i18n anahtarını üretir / Builds i18n lookup key for a canonical theme ID
    pub fn theme_i18n_key(theme_id: &str) -> String {
        format!("{THEME_I18N_PREFIX}{theme_id}")
    }
}

fn find_key_ignore_case<'a, V>(map: &'a BTreeMap<String, V>, needle: &str) -> Option<&'a str> {
    map.keys()
        .find(|key| key.eq_ignore_ascii_case(needle))
        .map(String::as_str)
}

fn validate_theme_order(
    order: &[String],
    themes: &BTreeMap<String, ThemePalette>,
) -> Result<(), ConfigError> {
    let mut seen = HashSet::new();
    for id in order {
        if !themes.contains_key(id) {
            return Err(ConfigError::Validation(format!(
                "theme_order references unknown theme: {id}"
            )));
        }
        if !seen.insert(id.as_str()) {
            return Err(ConfigError::Validation(format!(
                "duplicate theme_order entry: {id}"
            )));
        }
    }
    Ok(())
}

fn validate_aliases(
    aliases: &BTreeMap<String, String>,
    themes: &BTreeMap<String, ThemePalette>,
) -> Result<(), ConfigError> {
    for (alias, target) in aliases {
        if !themes.contains_key(target) {
            return Err(ConfigError::Validation(format!(
                "theme alias '{alias}' targets unknown theme '{target}'"
            )));
        }
    }
    Ok(())
}

fn validate_palette(palette: &ThemePalette) -> Result<(), ConfigError> {
    let colors = [
        &palette.background,
        &palette.surface,
        &palette.card,
        &palette.border,
        &palette.primary,
        &palette.secondary,
        &palette.text_primary,
        &palette.text_muted,
        &palette.success,
        &palette.warning,
        &palette.danger,
        &palette.chart_cpu,
        &palette.chart_gpu,
        &palette.chart_fan,
    ];
    for hex in colors {
        if !is_valid_hex_color(hex) {
            return Err(ConfigError::Validation(format!(
                "invalid hex color token: {hex}"
            )));
        }
    }
    Ok(())
}

fn is_valid_hex_color(value: &str) -> bool {
    value.len() == HEX_COLOR_LEN
        && value.starts_with(HEX_PREFIX)
        && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

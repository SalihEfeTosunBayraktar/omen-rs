use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

// Çok dilli metin kataloğu / Multi-language text catalog loaded from config/i18n.json
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct I18nCatalog {
    pub default_language: String,
    pub languages: HashMap<String, HashMap<String, String>>,
}

impl I18nCatalog {
    // Katalogda varsayılan dilin bulunduğunu doğrular / Ensures default language bundle exists
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !self.languages.contains_key(&self.default_language) {
            return Err(ConfigError::Validation(format!(
                "default language '{}' missing in i18n catalog",
                self.default_language
            )));
        }
        Ok(())
    }

    // Verilen dil ve anahtar için metin getirir / Resolves localized string with default-language fallback
    pub fn text<'a>(&'a self, lang: &str, key: &'a str) -> &'a str {
        if let Some(bundle) = self.languages.get(lang) {
            if let Some(value) = bundle.get(key) {
                return value.as_str();
            }
        }
        if let Some(default_bundle) = self.languages.get(&self.default_language) {
            if let Some(value) = default_bundle.get(key) {
                return value.as_str();
            }
        }
        key
    }

    // Desteklenen dil kodlarını sıralı döndürür / Returns sorted available language codes
    pub fn available_languages(&self) -> Vec<String> {
        let mut langs: Vec<String> = self.languages.keys().cloned().collect();
        langs.sort();
        langs
    }
}

use thiserror::Error;

// Donanım ve WMI erişim hataları / Hardware and WMI transport errors
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum HardwareError {
    #[error("access denied: {0}")]
    AccessDenied(String),
    #[error("wmi transport failed: {0}")]
    Transport(String),
    #[error("bios returned error code {code} ({reason})")]
    BiosReturnCode { code: u32, reason: String },
    #[error("invalid response payload: {0}")]
    InvalidPayload(String),
    #[error("unsupported on platform: {0}")]
    UnsupportedPlatform(String),
}

// İş mantığı ve güvenlik katmanı hataları / Service and safety validation errors
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ServiceError {
    #[error("safe mode is enabled; write operation blocked")]
    SafeModeBlocked,
    #[error("fan level {level} is invalid; allowed 0 or {min}..={max}")]
    InvalidFanLevel { level: u8, min: u8, max: u8 },
    #[error("thermal policy unsupported: {0}")]
    UnsupportedPolicy(String),
    #[error("hardware failure: {0}")]
    Hardware(#[from] HardwareError),
}

// Yapılandırma yükleme ve doğrulama hataları / Configuration loading and validation errors
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config directory not found: {0}")]
    DirectoryNotFound(String),
    #[error("failed reading {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed parsing toml {path}: {source}")]
    TomlParse {
        path: String,
        #[source]
        source: toml::de::Error,
    },
    #[error("failed serializing toml: {0}")]
    TomlSerialize(#[from] toml::ser::Error),
    #[error("failed parsing json {path}: {source}")]
    JsonParse {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid configuration value: {0}")]
    Validation(String),
}

// Native window, Direct2D or DirectWrite failures in the flyout shell
#[derive(Debug, Error)]
#[error("ui error: {0}")]
pub struct UiError(pub String);

impl UiError {
    pub fn win(what: &str, err: impl std::fmt::Display) -> Self {
        Self(format!("{what} failed: {err}"))
    }
}

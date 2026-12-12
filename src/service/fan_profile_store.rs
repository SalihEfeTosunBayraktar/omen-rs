use std::fmt;

use crate::config::fan_curve_config::FanCurveSection;
use crate::model::fan_curve::{FanCurveConfig, SavedFanProfile};
use crate::service::curve_evaluator::sanitize_curve;

const DEFAULT_ID_PREFIX: &str = "profile";
const SLUG_SEPARATOR: char = '-';
const DUPLICATE_ID_START: usize = 2;

// Özel fan profili yönetim hataları / Custom fan profile CRUD validation errors
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    EmptyName,
    NameTooLong { max: usize },
    DuplicateName,
    MaxLimitReached { max: usize },
    NotFound,
}

impl ProfileError {
    // Hatanın merkezi i18n anahtarını döndürür / Maps error variant to its i18n message key
    pub fn i18n_key(&self) -> &'static str {
        match self {
            Self::EmptyName => "profile.err_empty_name",
            Self::NameTooLong { .. } => "profile.err_name_too_long",
            Self::DuplicateName => "profile.err_duplicate_name",
            Self::MaxLimitReached { .. } => "profile.err_max_limit",
            Self::NotFound => "profile.err_not_found",
        }
    }

    // Sınır ihlallerinde yapılandırılan üst limiti ek bilgi olarak verir / Optional limit detail
    pub fn detail(&self) -> Option<String> {
        match self {
            Self::NameTooLong { max } | Self::MaxLimitReached { max } => Some(max.to_string()),
            Self::EmptyName | Self::DuplicateName | Self::NotFound => None,
        }
    }
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "profile name cannot be empty"),
            Self::NameTooLong { max } => write!(f, "profile name exceeds {max} characters"),
            Self::DuplicateName => write!(f, "profile name already exists"),
            Self::MaxLimitReached { max } => write!(f, "maximum saved profiles reached ({max})"),
            Self::NotFound => write!(f, "profile not found"),
        }
    }
}

impl std::error::Error for ProfileError {}

// Geçerli eğriden yeni adlandırılmış özel fan profili oluşturur / Creates a validated named fan profile
pub fn create_profile(
    profiles: &mut Vec<SavedFanProfile>,
    name: &str,
    curve: &FanCurveConfig,
    bounds: &FanCurveSection,
) -> Result<SavedFanProfile, ProfileError> {
    if profiles.len() >= bounds.max_saved_profiles {
        return Err(ProfileError::MaxLimitReached {
            max: bounds.max_saved_profiles,
        });
    }
    let trimmed = validate_profile_name(profiles, name, bounds.max_profile_name_len, None)?;
    let id = generate_unique_id(profiles, trimmed);
    let profile = SavedFanProfile {
        id,
        name: trimmed.to_string(),
        curve: sanitize_curve(curve, bounds),
    };
    profiles.push(profile.clone());
    Ok(profile)
}

// Mevcut özel profilin eğri verisini güncelleyip doğrular / Updates a saved profile's sanitized curve
pub fn update_profile_curve(
    profiles: &mut [SavedFanProfile],
    id: &str,
    curve: &FanCurveConfig,
    bounds: &FanCurveSection,
) -> Result<(), ProfileError> {
    let target = profiles
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or(ProfileError::NotFound)?;
    target.curve = sanitize_curve(curve, bounds);
    Ok(())
}

// Özel profili kendi kimliğini hariç tutarak benzersiz yeni adla günceller / Renames a saved profile
pub fn rename_profile(
    profiles: &mut [SavedFanProfile],
    id: &str,
    new_name: &str,
    max_name_len: usize,
) -> Result<(), ProfileError> {
    let idx = profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or(ProfileError::NotFound)?;
    let trimmed = validate_profile_name(profiles, new_name, max_name_len, Some(id))?;
    profiles[idx].name = trimmed.to_string();
    Ok(())
}

// Belirtilen kimlikteki özel profili listeden siler / Deletes a saved profile by id
pub fn delete_profile(profiles: &mut Vec<SavedFanProfile>, id: &str) -> Result<(), ProfileError> {
    let idx = profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or(ProfileError::NotFound)?;
    profiles.remove(idx);
    Ok(())
}

// Kimliğe göre özel profili bulur / Finds a saved profile by id
pub fn find_profile<'a>(profiles: &'a [SavedFanProfile], id: &str) -> Option<&'a SavedFanProfile> {
    profiles.iter().find(|p| p.id == id)
}

fn validate_profile_name<'a>(
    profiles: &[SavedFanProfile],
    raw_name: &'a str,
    max_name_len: usize,
    exclude_id: Option<&str>,
) -> Result<&'a str, ProfileError> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return Err(ProfileError::EmptyName);
    }
    if trimmed.chars().count() > max_name_len {
        return Err(ProfileError::NameTooLong { max: max_name_len });
    }
    let needle = trimmed.to_lowercase();
    let duplicate = profiles.iter().any(|p| {
        exclude_id.is_none_or(|ex| p.id != ex) && p.name.trim().to_lowercase() == needle
    });
    if duplicate {
        return Err(ProfileError::DuplicateName);
    }
    Ok(trimmed)
}

fn generate_unique_id(profiles: &[SavedFanProfile], name: &str) -> String {
    let base = slugify_name(name);
    if !profiles.iter().any(|p| p.id == base) {
        return base;
    }
    let mut suffix = DUPLICATE_ID_START;
    loop {
        let candidate = format!("{base}{SLUG_SEPARATOR}{suffix}");
        if !profiles.iter().any(|p| p.id == candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

fn slugify_name(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut last_was_sep = true;
    for ch in name.chars() {
        if let Some(ascii) = map_slug_char(ch) {
            slug.push(ascii);
            last_was_sep = false;
        } else if !last_was_sep {
            slug.push(SLUG_SEPARATOR);
            last_was_sep = true;
        }
    }
    let trimmed = slug.trim_matches(SLUG_SEPARATOR);
    if trimmed.is_empty() {
        DEFAULT_ID_PREFIX.to_string()
    } else {
        trimmed.to_string()
    }
}

fn map_slug_char(ch: char) -> Option<char> {
    match ch {
        'ç' | 'Ç' => Some('c'),
        'ğ' | 'Ğ' => Some('g'),
        'ı' | 'İ' => Some('i'),
        'ö' | 'Ö' => Some('o'),
        'ş' | 'Ş' => Some('s'),
        'ü' | 'Ü' => Some('u'),
        c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
        _ => None,
    }
}

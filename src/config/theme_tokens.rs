use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

// DirectWrite font families and sizes (DIP)
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FontTokens {
    pub family: String,
    pub icon_family: String,
    pub icon_fallback: String,
    pub title: f32,
    pub body: f32,
    pub caption: f32,
    pub value: f32,
    pub icon: f32,
}

// Flyout geometry in DIPs; every size the renderer and hit-testing share lives here
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LayoutTokens {
    pub flyout_width: f32,
    pub padding: f32,
    pub gap: f32,
    pub corner_radius: f32,
    pub control_radius: f32,
    pub header_height: f32,
    pub row_height: f32,
    pub segment_height: f32,
    pub telemetry_height: f32,
    pub banner_height: f32,
    pub slider_height: f32,
    pub slider_track: f32,
    pub slider_thumb: f32,
    pub toggle_width: f32,
    pub toggle_height: f32,
    pub chip_height: f32,
    pub chip_pad: f32,
    pub curve_height: f32,
    pub curve_pad_left: f32,
    pub curve_pad_bottom: f32,
    pub curve_pad_top: f32,
    pub curve_pad_right: f32,
    pub curve_node_radius: f32,
    pub curve_hit_radius: f32,
    pub logo_size: f32,
    pub accent_tint_alpha: f32,
    pub stroke: f32,
}

pub fn validate_tokens(fonts: &FontTokens, layout: &LayoutTokens) -> Result<(), ConfigError> {
    let font_ok = !fonts.family.trim().is_empty()
        && !fonts.icon_family.trim().is_empty()
        && [fonts.title, fonts.body, fonts.caption, fonts.value, fonts.icon]
            .iter()
            .all(|v| *v > 0.0);
    let sizes = [
        layout.flyout_width,
        layout.padding,
        layout.row_height,
        layout.segment_height,
        layout.telemetry_height,
        layout.banner_height,
        layout.curve_height,
        layout.stroke,
    ];
    if !font_ok || sizes.iter().any(|v| *v <= 0.0) {
        return Err(ConfigError::Validation(
            "theme fonts and layout tokens must be positive".into(),
        ));
    }
    Ok(())
}

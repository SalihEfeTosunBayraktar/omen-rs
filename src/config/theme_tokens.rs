use serde::{Deserialize, Serialize};

use crate::model::error::ConfigError;

// Boşluk tasarım belirteçleri / Spacing design tokens loaded from config/theme.json
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SpacingTokens {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
}

// Köşe yuvarlatma belirteçleri / Border radius design tokens
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RadiiTokens {
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub pill: f32,
}

// Yazı tipi boyut ölçeği belirteçleri / Typography scale tokens
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TypographyTokens {
    pub heading_lg: f32,
    pub heading_md: f32,
    pub body: f32,
    pub caption: f32,
    pub mono_metric: f32,
}

// Tepsi açılır penceresi ve fan eğrisi düzen belirteçleri / Tray flyout and curve layout tokens
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LayoutTokens {
    pub flyout_width: f32,
    pub flyout_margin_px: f32,
    pub flyout_header_height: f32,
    pub flyout_icon_btn_size: f32,
    pub flyout_height_compact: f32,
    pub flyout_height_manual: f32,
    pub flyout_height_curve_collapsed: f32,
    pub flyout_height_curve: f32,
    pub flyout_height_settings: f32,
    pub flyout_banner_extra_px: f32,
    pub bar_height: f32,
    pub icon_sm: f32,
    pub icon_md: f32,
    pub icon_lg: f32,
    pub stroke_width: f32,
    pub pill_pad_x: f32,
    pub pill_pad_y: f32,
    pub curve_canvas_height: f32,
    pub curve_pad_left: f32,
    pub curve_pad_right: f32,
    pub curve_pad_top: f32,
    pub curve_pad_bottom: f32,
    pub curve_node_radius: f32,
    pub curve_node_hover_radius: f32,
    pub curve_hit_radius: f32,
}

// Temel ölçü belirteçlerinin pozitif olduğunu doğrular / Ensures core dimension tokens are positive
pub fn validate_dimension_tokens(
    spacing: &SpacingTokens,
    typography: &TypographyTokens,
    layout: &LayoutTokens,
) -> Result<(), ConfigError> {
    if spacing.md <= 0.0
        || typography.body <= 0.0
        || layout.bar_height <= 0.0
        || layout.stroke_width <= 0.0
        || layout.curve_canvas_height <= 0.0
    {
        return Err(ConfigError::Validation(
            "spacing, typography, and layout tokens must be positive".into(),
        ));
    }
    validate_flyout_tokens(layout)
}

// Tepsi açılır penceresi düzen belirteçlerinin pozitifliğini doğrular / Validates positive flyout tokens
fn validate_flyout_tokens(layout: &LayoutTokens) -> Result<(), ConfigError> {
    if layout.flyout_width <= 0.0
        || layout.flyout_margin_px <= 0.0
        || layout.flyout_header_height <= 0.0
        || layout.flyout_icon_btn_size <= 0.0
        || layout.flyout_height_compact <= 0.0
        || layout.flyout_height_manual <= 0.0
        || layout.flyout_height_curve_collapsed <= 0.0
        || layout.flyout_height_curve <= 0.0
        || layout.flyout_height_settings <= 0.0
        || layout.flyout_banner_extra_px <= 0.0
    {
        return Err(ConfigError::Validation(
            "flyout layout tokens must be positive".into(),
        ));
    }
    Ok(())
}

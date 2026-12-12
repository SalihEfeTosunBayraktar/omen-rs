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

// Pencere, ızgara ve grafik düzen belirteçleri / Window, grid, and chart layout tokens
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LayoutTokens {
    pub window_width: f32,
    pub window_height: f32,
    pub min_window_width: f32,
    pub min_window_height: f32,
    pub header_height: f32,
    pub resize_border_px: f32,
    pub top_resize_border_px: f32,
    pub win_ctrl_width: f32,
    pub win_ctrl_height: f32,
    pub win_ctrl_icon: f32,
    pub sidebar_width: f32,
    pub wide_breakpoint: f32,
    pub compact_header_breakpoint: f32,
    pub desktop_grid_breakpoint: f32,
    pub tablet_grid_breakpoint: f32,
    pub card_min_height: f32,
    pub compact_card_min_height: f32,
    pub chart_height: f32,
    pub bar_height: f32,
    pub icon_sm: f32,
    pub icon_md: f32,
    pub icon_lg: f32,
    pub stroke_width: f32,
    pub chart_stroke_width: f32,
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
        || layout.window_width <= 0.0
        || layout.header_height <= 0.0
        || layout.resize_border_px <= 0.0
        || layout.top_resize_border_px <= 0.0
        || layout.win_ctrl_width <= 0.0
        || layout.win_ctrl_height <= 0.0
        || layout.win_ctrl_icon <= 0.0
        || layout.wide_breakpoint <= 0.0
        || layout.compact_header_breakpoint <= 0.0
        || layout.tablet_grid_breakpoint <= 0.0
        || layout.desktop_grid_breakpoint <= layout.tablet_grid_breakpoint
        || layout.compact_card_min_height <= 0.0
        || layout.curve_canvas_height <= 0.0
    {
        return Err(ConfigError::Validation(
            "spacing, typography, and layout tokens must be positive".into(),
        ));
    }
    Ok(())
}

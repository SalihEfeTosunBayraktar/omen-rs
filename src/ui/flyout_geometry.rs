use crate::config::theme_tokens::LayoutTokens;
use crate::model::hardware::FanMode;
use crate::ui::actions::NavTab;

// Görev çubuğu hariç ekran çalışma alanı / Screen work-area rectangle excluding taskbar
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

// Aktif görünüm, fan modu, grafik durumu ve uyarı şeridine göre pencere boyutunu hesaplar / Computes target flyout size
pub fn target_flyout_size(
    tab: NavTab,
    mode: FanMode,
    curve_expanded: bool,
    has_banner: bool,
    layout: &LayoutTokens,
) -> (f32, f32) {
    let banner_extra = if has_banner {
        layout.flyout_banner_extra_px
    } else {
        0.0
    };
    let height = match tab {
        NavTab::Settings => layout.flyout_height_settings,
        NavTab::Main => match mode {
            FanMode::Auto | FanMode::MaxFan => layout.flyout_height_compact + banner_extra,
            FanMode::Manual { .. } => layout.flyout_height_manual + banner_extra,
            FanMode::Curve { .. } => {
                let base = if curve_expanded {
                    layout.flyout_height_curve
                } else {
                    layout.flyout_height_curve_collapsed
                };
                base + banner_extra
            }
        },
    };
    (layout.flyout_width, height)
}

// Açılır pencereyi çalışma alanının sağ alt köşesine güvenli biçimde sabitler / Anchors flyout bottom-right
pub fn compute_flyout_origin(
    area: WorkArea,
    win_w: i32,
    win_h: i32,
    margin: i32,
) -> (i32, i32) {
    let safe_w = win_w.max(0);
    let safe_h = win_h.max(0);
    let safe_margin = margin.max(0);
    let x = area
        .right
        .saturating_sub(safe_w)
        .saturating_sub(safe_margin)
        .max(area.left.saturating_add(safe_margin));
    let y = area
        .bottom
        .saturating_sub(safe_h)
        .saturating_sub(safe_margin)
        .max(area.top.saturating_add(safe_margin));
    (x, y)
}

// RGB renk bileşenlerini Win32 COLORREF (0x00BBGGRR) biçimine paketler / Packs RGB into Win32 COLORREF
pub fn rgb_to_colorref(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

// Mantıksal egui noktasını DPI ölçekli fiziksel piksele çevirir / Scales logical points to physical px
pub fn scale_logical_to_physical(logical_px: f32, pixels_per_point: f32) -> i32 {
    if !logical_px.is_finite()
        || !pixels_per_point.is_finite()
        || logical_px <= 0.0
        || pixels_per_point <= 0.0
    {
        return 0;
    }
    (logical_px * pixels_per_point).round() as i32
}

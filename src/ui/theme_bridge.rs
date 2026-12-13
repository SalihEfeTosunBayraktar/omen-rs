use egui::{Color32, CornerRadius, Frame, Margin, Stroke, Style, TextStyle, Visuals};

use crate::config::theme::{ThemeConfig, ThemePalette};
pub use crate::ui::color_utils::{
    blend_over, contrast_ratio, parse_hex_color, relative_luminance, with_alpha,
};

pub const ALPHA_BANNER_BG: u8 = 24;
pub const ALPHA_PILL_BG: u8 = 22;
pub const SELECTED_BG_ALPHA: u8 = 22;
pub const DANGER_HOVER_BG_ALPHA: u8 = 28;
const ALPHA_HOVER_BLEND: u8 = 24;
const ALPHA_ACTIVE_BLEND: u8 = 44;
const ALPHA_BORDER_SOFT: u8 = 110;
const SELECTION_ALPHA: u8 = 90;

// Çözümlenmiş tema renk paleti / Pre-parsed egui Color32 palette from config/theme.json
#[derive(Debug, Clone, Copy)]
pub struct ResolvedPalette {
    pub background: Color32,
    pub surface: Color32,
    pub card: Color32,
    pub border: Color32,
    pub primary: Color32,
    pub secondary: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub chart_cpu: Color32,
    pub chart_gpu: Color32,
    pub chart_fan: Color32,
}

impl ResolvedPalette {
    // JSON hex paletini egui renklerine çevirir / Parses hex theme tokens into egui colors
    pub fn from_palette(p: &ThemePalette) -> Self {
        Self {
            background: parse_hex_color(&p.background),
            surface: parse_hex_color(&p.surface),
            card: parse_hex_color(&p.card),
            border: parse_hex_color(&p.border),
            primary: parse_hex_color(&p.primary),
            secondary: parse_hex_color(&p.secondary),
            text_primary: parse_hex_color(&p.text_primary),
            text_muted: parse_hex_color(&p.text_muted),
            success: parse_hex_color(&p.success),
            warning: parse_hex_color(&p.warning),
            danger: parse_hex_color(&p.danger),
            chart_cpu: parse_hex_color(&p.chart_cpu),
            chart_gpu: parse_hex_color(&p.chart_gpu),
            chart_fan: parse_hex_color(&p.chart_fan),
        }
    }
}

// Tema belirteçlerini egui görsel stiline çeviren köprü / Bridge from ThemeConfig to egui styles
#[derive(Debug, Clone)]
pub struct ThemeBridge {
    pub palette: ResolvedPalette,
    pub is_dark: bool,
    pub config: ThemeConfig,
}

impl ThemeBridge {
    pub fn new(config: &ThemeConfig, theme_name: &str) -> Self {
        let raw_palette = config.palette_for(theme_name);
        let is_dark = raw_palette.is_dark;
        let palette = ResolvedPalette::from_palette(raw_palette);
        Self {
            palette,
            is_dark,
            config: config.clone(),
        }
    }

    // Aktif temayı egui bağlamına uygular / Applies visuals and typography scale to egui context
    pub fn apply_to_ctx(&self, ctx: &egui::Context) {
        let mut style = Style {
            visuals: self.build_visuals(),
            ..Default::default()
        };
        let typo = &self.config.typography;
        style
            .text_styles
            .insert(TextStyle::Heading, egui::FontId::proportional(typo.heading_lg));
        style
            .text_styles
            .insert(TextStyle::Body, egui::FontId::proportional(typo.body));
        style
            .text_styles
            .insert(TextStyle::Button, egui::FontId::proportional(typo.body));
        style
            .text_styles
            .insert(TextStyle::Small, egui::FontId::proportional(typo.caption));
        style
            .text_styles
            .insert(TextStyle::Monospace, egui::FontId::monospace(typo.body));
        style.spacing.item_spacing = egui::vec2(self.config.spacing.sm, self.config.spacing.sm);
        ctx.set_style(style);
    }

    // Açık/koyu paletten egui::Visuals üretir / Builds egui::Visuals from resolved palette tokens
    pub fn build_visuals(&self) -> Visuals {
        let p = &self.palette;
        let radius = CornerRadius::same(self.config.radii.md as u8);
        let stroke = Stroke::new(self.config.layout.stroke_width, p.border);
        let mut visuals = if self.is_dark { Visuals::dark() } else { Visuals::light() };
        visuals.override_text_color = Some(p.text_primary);
        visuals.panel_fill = p.background;
        visuals.window_fill = p.surface;
        visuals.faint_bg_color = p.surface;
        visuals.extreme_bg_color = p.card;
        visuals.window_stroke = stroke;
        visuals.window_corner_radius = CornerRadius::same(self.config.radii.lg as u8);
        visuals.selection.bg_fill = with_alpha(p.primary, SELECTION_ALPHA);
        visuals.selection.stroke = Stroke::new(self.config.layout.stroke_width, p.primary);
        apply_widget_visuals(&mut visuals, p, radius, self.config.layout.stroke_width);
        visuals
    }

    // Kart bileşeni için standart çerçeve / Standard elevated card frame
    pub fn card_frame(&self) -> Frame {
        let pad_x = self.config.spacing.md as i8;
        let pad_y = (self.config.spacing.sm + 2.0) as i8;
        Frame::new()
            .fill(self.palette.card)
            .stroke(Stroke::new(self.config.layout.stroke_width, self.palette.border))
            .corner_radius(CornerRadius::same(self.config.radii.lg as u8))
            .inner_margin(Margin::symmetric(pad_x, pad_y))
    }

    // Üst/yan panel yüzeyi için çerçeve / Surface panel frame for header and navigation
    pub fn surface_frame(&self) -> Frame {
        let pad_x = self.config.spacing.md as i8;
        let pad_y = self.config.spacing.sm as i8;
        Frame::new()
            .fill(self.palette.surface)
            .stroke(Stroke::new(self.config.layout.stroke_width, self.palette.border))
            .inner_margin(Margin::symmetric(pad_x, pad_y))
    }

    // Anlamlı renkli uyarı veya bilgi şeridi / Semantic tinted banner frame
    pub fn banner_frame(&self, accent: Color32) -> Frame {
        let pad = self.config.spacing.md as i8;
        Frame::new()
            .fill(with_alpha(accent, ALPHA_BANNER_BG))
            .stroke(Stroke::new(
                self.config.layout.stroke_width,
                with_alpha(accent, ALPHA_BORDER_SOFT),
            ))
            .corner_radius(CornerRadius::same(self.config.radii.md as u8))
            .inner_margin(Margin::same(pad))
    }

    // Yuvarlak durum rozeti çerçevesi / Rounded status pill frame
    pub fn pill_frame(&self, accent: Color32) -> Frame {
        Frame::new()
            .fill(with_alpha(accent, ALPHA_PILL_BG))
            .stroke(Stroke::new(
                self.config.layout.stroke_width,
                with_alpha(accent, ALPHA_BORDER_SOFT),
            ))
            .corner_radius(CornerRadius::same(u8::MAX))
            .inner_margin(Margin::symmetric(
                self.config.layout.pill_pad_x as i8,
                self.config.layout.pill_pad_y as i8,
            ))
    }
}

fn apply_widget_visuals(
    visuals: &mut Visuals,
    p: &ResolvedPalette,
    radius: CornerRadius,
    stroke_w: f32,
) {
    let border = Stroke::new(stroke_w, p.border);
    let active_border = Stroke::new(stroke_w, p.primary);
    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(stroke_w, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = border;
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.inactive.fg_stroke = Stroke::new(stroke_w, p.text_primary);
    visuals.widgets.inactive.bg_stroke = border;
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = with_alpha(p.primary, ALPHA_HOVER_BLEND);
    visuals.widgets.hovered.weak_bg_fill = with_alpha(p.primary, ALPHA_HOVER_BLEND);
    visuals.widgets.hovered.fg_stroke = Stroke::new(stroke_w, p.text_primary);
    visuals.widgets.hovered.bg_stroke = active_border;
    visuals.widgets.hovered.corner_radius = radius;

    // egui strong_text_color() active.fg_stroke kullandığından yüksek kontrastlı metin korunur / Keeps strong text readable
    let active_bg = blend_over(with_alpha(p.primary, ALPHA_ACTIVE_BLEND), p.surface);
    visuals.widgets.active.bg_fill = active_bg;
    visuals.widgets.active.weak_bg_fill = active_bg;
    visuals.widgets.active.fg_stroke = Stroke::new(stroke_w, p.text_primary);
    visuals.widgets.active.bg_stroke = active_border;
    visuals.widgets.active.corner_radius = radius;
}

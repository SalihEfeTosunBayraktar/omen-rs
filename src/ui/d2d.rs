use std::collections::HashMap;

use windows::core::PCWSTR;
use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};

use crate::config::FontTokens;
use crate::model::error::UiError;
use crate::ui::geometry::RectF;
use crate::ui::items::{Align, TextStyle};

const EMPTY_LOCALE: [u16; 1] = [0];
const MEASURE_EXTENT: f32 = 2000.0;
const STYLES: [TextStyle; 6] =
    [TextStyle::Title, TextStyle::Body, TextStyle::Strong, TextStyle::Caption, TextStyle::Value, TextStyle::Glyph];
const ALIGNS: [Align; 3] = [Align::Left, Align::Center, Align::Right];

// Every DirectWrite format the flyout uses, created once per process
pub struct TextFormats {
    formats: HashMap<(TextStyle, Align), IDWriteTextFormat>,
}

impl TextFormats {
    pub fn new(dwrite: &IDWriteFactory, fonts: &FontTokens) -> Result<Self, UiError> {
        let icon_family = if font_installed(dwrite, &fonts.icon_family) { &fonts.icon_family } else { &fonts.icon_fallback };
        let mut formats = HashMap::new();
        for style in STYLES {
            let (family, size, weight) = style_spec(style, fonts, icon_family);
            for align in ALIGNS {
                formats.insert((style, align), create_format(dwrite, family, size, weight, align)?);
            }
        }
        Ok(Self { formats })
    }

    pub fn get(&self, style: TextStyle, align: Align) -> Option<&IDWriteTextFormat> {
        self.formats.get(&(style, align))
    }
}

fn style_spec<'a>(style: TextStyle, f: &'a FontTokens, icon: &'a str) -> (&'a str, f32, DWRITE_FONT_WEIGHT) {
    match style {
        TextStyle::Title => (&f.family, f.title, DWRITE_FONT_WEIGHT_SEMI_BOLD),
        TextStyle::Body => (&f.family, f.body, DWRITE_FONT_WEIGHT_NORMAL),
        TextStyle::Strong => (&f.family, f.body, DWRITE_FONT_WEIGHT_SEMI_BOLD),
        TextStyle::Caption => (&f.family, f.caption, DWRITE_FONT_WEIGHT_NORMAL),
        TextStyle::Value => (&f.family, f.value, DWRITE_FONT_WEIGHT_SEMI_BOLD),
        TextStyle::Glyph => (icon, f.icon, DWRITE_FONT_WEIGHT_NORMAL),
    }
}

fn font_installed(dwrite: &IDWriteFactory, family: &str) -> bool {
    let mut collection: Option<IDWriteFontCollection> = None;
    if unsafe { dwrite.GetSystemFontCollection(&mut collection, false) }.is_err() {
        return false;
    }
    let Some(collection) = collection else { return false };
    let wide = wide_null(family);
    let (mut index, mut exists) = (0u32, BOOL::default());
    unsafe { collection.FindFamilyName(PCWSTR(wide.as_ptr()), &mut index, &mut exists) }.is_ok() && exists.as_bool()
}

fn create_format(
    dwrite: &IDWriteFactory, family: &str, size: f32, weight: DWRITE_FONT_WEIGHT, align: Align,
) -> Result<IDWriteTextFormat, UiError> {
    let family_w = wide_null(family);
    let fmt = unsafe {
        dwrite.CreateTextFormat(
            PCWSTR(family_w.as_ptr()), None, weight, DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL, size, PCWSTR(EMPTY_LOCALE.as_ptr()),
        )
    }
    .map_err(|e| UiError::win("CreateTextFormat", e))?;
    let alignment = match align {
        Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
        Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
    };
    let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
    unsafe {
        let _ = fmt.SetTextAlignment(alignment);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = fmt.SetTrimming(&trimming, None);
    }
    Ok(fmt)
}

pub fn measure_text(dwrite: &IDWriteFactory, formats: &TextFormats, text: &str, style: TextStyle) -> f32 {
    let Some(format) = formats.get(style, Align::Left) else { return 0.0 };
    let wide: Vec<u16> = text.encode_utf16().collect();
    let Ok(layout) = (unsafe { dwrite.CreateTextLayout(&wide, format, MEASURE_EXTENT, MEASURE_EXTENT) }) else {
        return 0.0;
    };
    let mut metrics = DWRITE_TEXT_METRICS::default();
    match unsafe { layout.GetMetrics(&mut metrics) } {
        Ok(()) => metrics.widthIncludingTrailingWhitespace.ceil(),
        Err(_) => 0.0,
    }
}

pub fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

pub fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

// Thin drawing facade over one render target and a single recolored solid brush
pub struct Canvas<'a> {
    pub rt: &'a ID2D1RenderTarget,
    pub brush: &'a ID2D1SolidColorBrush,
    pub formats: &'a TextFormats,
}

impl Canvas<'_> {
    fn paint(&self, color: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color) };
        self.brush
    }

    pub fn fill_round(&self, r: RectF, radius: f32, color: D2D1_COLOR_F) {
        let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r), radiusX: radius, radiusY: radius };
        unsafe { self.rt.FillRoundedRectangle(&rr, self.paint(color)) };
    }

    pub fn stroke_round(&self, r: RectF, radius: f32, width: f32, color: D2D1_COLOR_F) {
        let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r), radiusX: radius, radiusY: radius };
        unsafe { self.rt.DrawRoundedRectangle(&rr, self.paint(color), width, None) };
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: D2D1_COLOR_F) {
        let e = D2D1_ELLIPSE { point: pt(cx, cy), radiusX: radius, radiusY: radius };
        unsafe { self.rt.FillEllipse(&e, self.paint(color)) };
    }

    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, color: D2D1_COLOR_F) {
        unsafe { self.rt.DrawLine(pt(a.0, a.1), pt(b.0, b.1), self.paint(color), width, None) };
    }

    pub fn text(&self, r: RectF, text: &str, style: TextStyle, align: Align, color: D2D1_COLOR_F) {
        let Some(format) = self.formats.get(style, align) else { return };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let brush = self.paint(color);
        unsafe {
            self.rt.DrawText(&wide, format, &d2d_rect(r), brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
}

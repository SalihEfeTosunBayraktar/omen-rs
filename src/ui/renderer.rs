use windows::core::Interface;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::config::FontTokens;
use crate::model::error::UiError;
use crate::ui::color::Palette;
use crate::ui::d2d::{measure_text, Canvas, TextFormats};
use crate::ui::draw::{draw_frame, Frame};
use crate::ui::items::{HitTarget, Layout, TextStyle};
use crate::ui::state::UiState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderOutcome {
    Done,
    Redraw,
}

// Per-frame inputs that are not part of the layout itself
pub struct FrameInput<'a> {
    pub layout: &'a Layout,
    pub state: &'a UiState,
    pub palette: &'a Palette,
    pub hover: Option<HitTarget>,
}

// Direct2D/DirectWrite factories plus the lazily created HWND render target
pub struct Renderer {
    pub factory: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub formats: TextFormats,
    target: Option<ID2D1HwndRenderTarget>,
}

impl Renderer {
    pub fn new(fonts: &FontTokens) -> Result<Self, UiError> {
        let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| UiError::win("D2D1CreateFactory", e))?;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| UiError::win("DWriteCreateFactory", e))?;
        let formats = TextFormats::new(&dwrite, fonts)?;
        Ok(Self { factory, dwrite, formats, target: None })
    }

    pub fn measure(&self, text: &str, style: TextStyle) -> f32 {
        measure_text(&self.dwrite, &self.formats, text, style)
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: f32) {
        if let Some(rt) = &self.target {
            let size = D2D_SIZE_U { width: width_px.max(1), height: height_px.max(1) };
            unsafe {
                let _ = rt.Resize(&size);
                rt.SetDpi(dpi, dpi);
            }
        }
    }

    pub fn render(&mut self, hwnd: HWND, size_px: (u32, u32), dpi: f32, input: &FrameInput<'_>) -> Result<RenderOutcome, UiError> {
        let rt = match self.target.clone() {
            Some(rt) => rt,
            None => self.create_target(hwnd, size_px, dpi)?,
        };
        let base: ID2D1RenderTarget = rt.cast().map_err(|e| UiError::win("ID2D1RenderTarget cast", e))?;
        unsafe { base.BeginDraw() };
        paint_into(&base, &self.formats, input)?;
        match unsafe { base.EndDraw(None, None) } {
            Ok(()) => Ok(RenderOutcome::Done),
            Err(err) => {
                self.target = None;
                if err.code() == D2DERR_RECREATE_TARGET {
                    Ok(RenderOutcome::Redraw)
                } else {
                    Err(UiError::win("EndDraw", err))
                }
            }
        }
    }

    fn create_target(&mut self, hwnd: HWND, (w, h): (u32, u32), dpi: f32) -> Result<ID2D1HwndRenderTarget, UiError> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
            dpiX: dpi,
            dpiY: dpi,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U { width: w.max(1), height: h.max(1) },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let rt = unsafe { self.factory.CreateHwndRenderTarget(&props, &hwnd_props) }
            .map_err(|e| UiError::win("CreateHwndRenderTarget", e))?;
        self.target = Some(rt.clone());
        Ok(rt)
    }
}

// Draws one frame into any render target (window or offscreen WIC bitmap) between Begin/EndDraw
pub fn paint_into(rt: &ID2D1RenderTarget, formats: &TextFormats, input: &FrameInput<'_>) -> Result<(), UiError> {
    let white = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let brush = unsafe { rt.CreateSolidColorBrush(&white, None) }.map_err(|e| UiError::win("CreateSolidColorBrush", e))?;
    let frame = Frame {
        canvas: Canvas { rt, brush: &brush, formats },
        palette: input.palette,
        t: &input.state.bundle.theme.layout,
        hover: input.hover,
        state: input.state,
    };
    draw_frame(&frame, input.layout);
    Ok(())
}

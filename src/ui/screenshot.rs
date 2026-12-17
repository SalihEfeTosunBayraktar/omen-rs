use std::path::Path;

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, D2D1_RENDER_TARGET_PROPERTIES};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA, IWICBitmapFrameEncode,
    IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

use crate::model::error::UiError;
use crate::ui::d2d::wide_null;
use crate::ui::renderer::{paint_into, FrameInput, Renderer};

const BASE_DPI: f32 = 96.0;

// Renders the flyout offscreen into a PNG (no window is ever shown); used for docs/screenshots
pub fn save_png(renderer: &Renderer, input: &FrameInput<'_>, path: &Path) -> Result<(), UiError> {
    let scale = input.state.bundle.app.shell.screenshot_scale.max(1.0);
    let w = (input.layout.width * scale).ceil() as u32;
    let h = (input.layout.height * scale).ceil() as u32;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| UiError::win("CoCreateInstance(WIC)", e))?;
    let bitmap = unsafe { wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad) }
        .map_err(|e| UiError::win("CreateBitmap", e))?;
    let props = D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: BASE_DPI * scale,
        dpiY: BASE_DPI * scale,
        ..Default::default()
    };
    let rt: ID2D1RenderTarget = unsafe { renderer.factory.CreateWicBitmapRenderTarget(&bitmap, &props) }
        .map_err(|e| UiError::win("CreateWicBitmapRenderTarget", e))?;
    unsafe { rt.BeginDraw() };
    paint_into(&rt, &renderer.formats, input)?;
    unsafe { rt.EndDraw(None, None) }.map_err(|e| UiError::win("EndDraw", e))?;
    encode_png(&wic, &bitmap.cast().map_err(|e| UiError::win("bitmap cast", e))?, (w, h), path)
}

fn encode_png(
    wic: &IWICImagingFactory,
    source: &windows::Win32::Graphics::Imaging::IWICBitmapSource,
    (w, h): (u32, u32),
    path: &Path,
) -> Result<(), UiError> {
    let err = |what: &'static str| move |e: windows::core::Error| UiError::win(what, e);
    let path_w = wide_null(&path.to_string_lossy());
    unsafe {
        let stream = wic.CreateStream().map_err(err("CreateStream"))?;
        stream.InitializeFromFilename(PCWSTR(path_w.as_ptr()), GENERIC_WRITE.0).map_err(err("InitializeFromFilename"))?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).map_err(err("CreateEncoder"))?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).map_err(err("Encoder.Initialize"))?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).map_err(err("CreateNewFrame"))?;
        let frame = frame.ok_or_else(|| UiError("CreateNewFrame returned no frame".into()))?;
        frame.Initialize(None).map_err(err("Frame.Initialize"))?;
        frame.SetSize(w, h).map_err(err("SetSize"))?;
        let mut format = GUID_WICPixelFormat32bppPBGRA;
        frame.SetPixelFormat(&mut format).map_err(err("SetPixelFormat"))?;
        frame.WriteSource(source, std::ptr::null()).map_err(err("WriteSource"))?;
        frame.Commit().map_err(err("Frame.Commit"))?;
        encoder.Commit().map_err(err("Encoder.Commit"))?;
    }
    Ok(())
}

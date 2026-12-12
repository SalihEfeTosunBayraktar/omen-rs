use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Event, UserData, ViewportCommand};

const MIN_POST_SNAPSHOT_FRAMES: u32 = 3;
const MAX_CAPTURE_WAIT_MS: u64 = 6000;
pub const CAPTURE_REPAINT_MS: u64 = 60;

// --screenshot bayrağı için GPU kare tampon yakalayıcısı / GPU framebuffer screenshot capture
pub struct ScreenshotCapture {
    path: PathBuf,
    post_snapshot_frames: u32,
    requested: bool,
    started_at: Instant,
}

impl ScreenshotCapture {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            post_snapshot_frames: 0,
            requested: false,
            started_at: Instant::now(),
        }
    }

    // Gelen Screenshot olayını PNG olarak kaydeder ve pencereyi kapatır / Saves PNG and closes window
    pub fn process_events(&mut self, ctx: &egui::Context) -> bool {
        let captured = ctx.input(|input| {
            input.events.iter().find_map(|ev| match ev {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        let Some(image) = captured else {
            return false;
        };
        let _ = save_color_image_png(&self.path, &image);
        ctx.send_viewport_cmd(ViewportCommand::Close);
        true
    }

    // İlk canlı veri gelip boyandıktan sonra kare yakalama ister / Waits for live data then captures
    pub fn maybe_request(&mut self, ctx: &egui::Context, has_snapshot: bool) {
        if self.requested {
            return;
        }
        if has_snapshot {
            self.post_snapshot_frames = self.post_snapshot_frames.saturating_add(1);
        }
        let timed_out = self.started_at.elapsed() >= Duration::from_millis(MAX_CAPTURE_WAIT_MS);
        if self.post_snapshot_frames >= MIN_POST_SNAPSHOT_FRAMES || timed_out {
            self.requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
        }
    }
}

fn save_color_image_png(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    image::save_buffer_with_format(
        path,
        image.as_raw(),
        image.width() as u32,
        image.height() as u32,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|e| e.to_string())
}

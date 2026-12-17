use crate::service::keyboard_lighting::{resolve_backlight, scale_colors, Rgb};
use crate::ui::state::{ActionFeedback, FeedbackOrigin, UiState, WorkerCommand};

// Transient keyboard panel state; colours and brightness themselves live in user settings
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyboardUi {
    pub expanded: bool,
    // Zone a picked colour goes to; None paints every zone
    pub zone: Option<usize>,
    restored: bool,
    backlight_restored: bool,
}

impl UiState {
    // Colours as last read from the BIOS; None hides the lighting controls (unsupported board)
    pub fn keyboard_hardware_colors(&self) -> Option<&Vec<Rgb>> {
        self.snapshot.as_ref()?.hardware.as_ref()?.keyboard_colors.as_ref()
    }

    // Unscaled colours shown in the panel: saved ones when they match the board's zone count
    pub fn keyboard_colors(&self) -> Option<Vec<Rgb>> {
        let hw = self.keyboard_hardware_colors()?;
        let saved = self.bundle.user_settings.keyboard.zone_colors().filter(|c| c.len() == hw.len());
        Some(saved.unwrap_or_else(|| hw.clone()))
    }

    // Toggle state: the BIOS reading resolved against the last state omen-rs wrote
    pub fn keyboard_backlight_on(&self) -> Option<bool> {
        let reported = self.snapshot.as_ref()?.hardware.as_ref()?.backlight_on;
        resolve_backlight(reported, self.bundle.user_settings.keyboard.backlight, self.bundle.app.keyboard.backlight_default_on)
    }

    pub fn set_saved_backlight(&mut self, on: bool) {
        self.bundle.user_settings.keyboard.backlight = Some(on);
        self.draft_settings.keyboard.backlight = Some(on);
    }

    // One-shot startup re-apply of the last written backlight state, same guards as the colours
    pub fn backlight_startup_command(&mut self) -> Option<WorkerCommand> {
        self.keyboard_backlight_on()?;
        if std::mem::replace(&mut self.keyboard_ui.backlight_restored, true) {
            return None;
        }
        let s = &self.bundle.user_settings;
        if !s.auto_apply_on_startup || s.safe_mode || !self.elevated || self.screenshot_mode {
            return None;
        }
        s.keyboard.backlight.map(WorkerCommand::SetBacklight)
    }

    pub fn keyboard_brightness(&self) -> u8 {
        self.bundle.user_settings.keyboard.brightness
    }

    pub fn toggle_keyboard_zone(&mut self, zone: usize) {
        let ui = &mut self.keyboard_ui;
        ui.zone = if ui.zone == Some(zone) { None } else { Some(zone) };
    }

    // Live brightness while dragging; written once on release
    pub fn set_keyboard_brightness(&mut self, pct: u8) {
        let min = self.bundle.app.keyboard.min_brightness;
        let pct = pct.clamp(min, 100);
        self.bundle.user_settings.keyboard.brightness = pct;
        self.draft_settings.keyboard.brightness = pct;
    }

    pub fn pick_keyboard_color(&mut self, rgb: Rgb) -> Option<WorkerCommand> {
        let mut colors = self.keyboard_colors()?;
        match self.keyboard_ui.zone.and_then(|z| colors.get_mut(z)) {
            Some(slot) => *slot = rgb,
            None => colors.iter_mut().for_each(|c| *c = rgb),
        }
        self.bundle.user_settings.keyboard.set_zone_colors(&colors);
        self.draft_settings.keyboard.set_zone_colors(&colors);
        self.keyboard_write()
    }

    // Persists the panel state and produces the brightness-scaled colour table write
    pub fn keyboard_write(&mut self) -> Option<WorkerCommand> {
        let colors = self.keyboard_colors()?;
        self.persist_quick_change();
        if self.is_safe_mode() {
            self.feedback = Some(ActionFeedback::err("error.safe_mode_blocked", None, FeedbackOrigin::SafeMode));
            return None;
        }
        Some(WorkerCommand::SetKeyboardColors(scale_colors(&colors, self.keyboard_brightness())))
    }

    // One-shot startup restore of saved colours, honouring the auto-apply and safe-mode settings
    pub fn keyboard_startup_command(&mut self) -> Option<WorkerCommand> {
        let hw = self.keyboard_hardware_colors()?.clone();
        if std::mem::replace(&mut self.keyboard_ui.restored, true) {
            return None;
        }
        let s = &self.bundle.user_settings;
        if !s.auto_apply_on_startup || s.safe_mode || !self.elevated || self.screenshot_mode {
            return None;
        }
        let saved = s.keyboard.zone_colors().filter(|c| c.len() == hw.len())?;
        let scaled = scale_colors(&saved, s.keyboard.brightness);
        (scaled != hw).then_some(WorkerCommand::SetKeyboardColors(scaled))
    }
}

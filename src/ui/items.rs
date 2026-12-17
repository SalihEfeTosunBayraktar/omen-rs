use crate::ui::geometry::RectF;

// Which of the two manual fan sliders an interaction targets
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanAxis {
    Cpu,
    Gpu,
}

// Binary preferences rendered as a single toggle row in Settings
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingToggle {
    Autostart,
    StartMinimized,
    AutoApply,
    SafeMode,
    ConfirmOgh,
}

// Every clickable element of the flyout; produced by layout, consumed by input
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    ThemeToggle,
    OpenSettings,
    Back,
    Exit,
    FanMode(u8),
    ThermalProfile(u8),
    LinkFans,
    FanSlider(FanAxis),
    CurveToggle,
    CurvePreset(u8),
    CurveSensor(u8),
    HysteresisDown,
    HysteresisUp,
    CurveCanvas,
    ProfileChip(u8),
    ProfileAdd,
    ProfileRename,
    ProfileDelete,
    ProfileConfirm,
    ProfileCancel,
    ProfileInput,
    Backlight,
    KeyboardPanel,
    KeyboardZone(u8),
    KeyboardAllZones,
    KeyboardPreset(u8),
    KeyboardBrightness,
    DismissFeedback,
    OghConfirm,
    OghCancel,
    ThemeChip(u8),
    Language(u8),
    Setting(SettingToggle),
    OghEndConflicting,
    OghEnd(u8),
    ResetDefaults,
}

// Semantic colors; the renderer maps them onto the active palette
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Muted,
    Accent,
    Warning,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextStyle {
    Title,
    Body,
    Strong,
    Caption,
    Value,
    Glyph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Card,
    Banner(Tone),
    Hairline,
    Logo,
    Track,
    Text { text: String, style: TextStyle, tone: Tone, align: Align },
    Segment { text: String, selected: bool },
    Chip { text: String, selected: bool, swatch: Option<String> },
    Swatch { color: [u8; 3], selected: bool },
    IconButton { glyph: &'static str, active: bool, tone: Tone },
    TextButton { text: String, tone: Tone },
    Toggle { on: bool },
    Slider { ratio: f32 },
    Input { text: String, placeholder: String },
    Curve,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub rect: RectF,
    pub kind: Kind,
    pub target: Option<HitTarget>,
    pub enabled: bool,
}

// A fully resolved frame: sizes, draw list and hit regions in one place
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
}

impl Layout {
    // Topmost enabled interactive item under the point
    pub fn hit_test(&self, x: f32, y: f32) -> Option<HitTarget> {
        self.items
            .iter()
            .rev()
            .find(|item| item.enabled && item.target.is_some() && item.rect.contains(x, y))
            .and_then(|item| item.target)
    }

    pub fn rect_of(&self, target: HitTarget) -> Option<RectF> {
        self.items.iter().find(|item| item.target == Some(target)).map(|item| item.rect)
    }
}

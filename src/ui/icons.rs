use egui::{Color32, Image, Vec2};

// Arayüzde kullanılan tek renkli SVG ikon kimlikleri / Monochrome stroke SVG icon identifiers
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    Logo,
    Fan,
    Cpu,
    Gpu,
    Memory,
    Battery,
    Shield,
    Settings,
    Sun,
    Moon,
    Alert,
    Activity,
    Keyboard,
    Link,
    ArrowLeft,
    Power,
    ChevronDown,
    ChevronUp,
}

// Test ve doğrulama için tüm ikon listesi / Full icon registry for asset verification
pub const ALL_ICONS: &[IconId] = &[
    IconId::Logo,
    IconId::Fan,
    IconId::Cpu,
    IconId::Gpu,
    IconId::Memory,
    IconId::Battery,
    IconId::Shield,
    IconId::Settings,
    IconId::Sun,
    IconId::Moon,
    IconId::Alert,
    IconId::Activity,
    IconId::Keyboard,
    IconId::Link,
    IconId::ArrowLeft,
    IconId::Power,
    IconId::ChevronDown,
    IconId::ChevronUp,
];

impl IconId {
    // İlgili SVG varlık dosya adını döndürür / Returns the asset filename under assets/icons/
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Logo => "logo.svg",
            Self::Fan => "fan.svg",
            Self::Cpu => "cpu.svg",
            Self::Gpu => "gpu.svg",
            Self::Memory => "memory.svg",
            Self::Battery => "battery.svg",
            Self::Shield => "shield.svg",
            Self::Settings => "settings.svg",
            Self::Sun => "sun.svg",
            Self::Moon => "moon.svg",
            Self::Alert => "alert.svg",
            Self::Activity => "activity.svg",
            Self::Keyboard => "keyboard.svg",
            Self::Link => "link.svg",
            Self::ArrowLeft => "arrow_left.svg",
            Self::Power => "power.svg",
            Self::ChevronDown => "chevron_down.svg",
            Self::ChevronUp => "chevron_up.svg",
        }
    }

    // Egui görüntü önbelleği için benzersiz URI / Unique URI for egui image cache lookup
    pub fn uri(self) -> &'static str {
        match self {
            Self::Logo => "bytes://icons/logo.svg",
            Self::Fan => "bytes://icons/fan.svg",
            Self::Cpu => "bytes://icons/cpu.svg",
            Self::Gpu => "bytes://icons/gpu.svg",
            Self::Memory => "bytes://icons/memory.svg",
            Self::Battery => "bytes://icons/battery.svg",
            Self::Shield => "bytes://icons/shield.svg",
            Self::Settings => "bytes://icons/settings.svg",
            Self::Sun => "bytes://icons/sun.svg",
            Self::Moon => "bytes://icons/moon.svg",
            Self::Alert => "bytes://icons/alert.svg",
            Self::Activity => "bytes://icons/activity.svg",
            Self::Keyboard => "bytes://icons/keyboard.svg",
            Self::Link => "bytes://icons/link.svg",
            Self::ArrowLeft => "bytes://icons/arrow_left.svg",
            Self::Power => "bytes://icons/power.svg",
            Self::ChevronDown => "bytes://icons/chevron_down.svg",
            Self::ChevronUp => "bytes://icons/chevron_up.svg",
        }
    }

    // Derleme zamanında gömülen ham SVG baytları / Compile-time embedded SVG bytes
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::Logo => include_bytes!("../../assets/icons/logo.svg"),
            Self::Fan => include_bytes!("../../assets/icons/fan.svg"),
            Self::Cpu => include_bytes!("../../assets/icons/cpu.svg"),
            Self::Gpu => include_bytes!("../../assets/icons/gpu.svg"),
            Self::Memory => include_bytes!("../../assets/icons/memory.svg"),
            Self::Battery => include_bytes!("../../assets/icons/battery.svg"),
            Self::Shield => include_bytes!("../../assets/icons/shield.svg"),
            Self::Settings => include_bytes!("../../assets/icons/settings.svg"),
            Self::Sun => include_bytes!("../../assets/icons/sun.svg"),
            Self::Moon => include_bytes!("../../assets/icons/moon.svg"),
            Self::Alert => include_bytes!("../../assets/icons/alert.svg"),
            Self::Activity => include_bytes!("../../assets/icons/activity.svg"),
            Self::Keyboard => include_bytes!("../../assets/icons/keyboard.svg"),
            Self::Link => include_bytes!("../../assets/icons/link.svg"),
            Self::ArrowLeft => include_bytes!("../../assets/icons/arrow_left.svg"),
            Self::Power => include_bytes!("../../assets/icons/power.svg"),
            Self::ChevronDown => include_bytes!("../../assets/icons/chevron_down.svg"),
            Self::ChevronUp => include_bytes!("../../assets/icons/chevron_up.svg"),
        }
    }

    // Ekran okuyucular için erişilebilir ikon etiketi / Accessible alt text for icon widgets
    pub fn alt_label(self) -> &'static str {
        match self {
            Self::Logo => "Omen-RS",
            Self::Fan => "Fan",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Memory => "Memory",
            Self::Battery => "Battery",
            Self::Shield => "Shield",
            Self::Settings => "Settings",
            Self::Sun => "Light Theme",
            Self::Moon => "Dark Theme",
            Self::Alert => "Alert",
            Self::Activity => "Activity",
            Self::Keyboard => "Keyboard",
            Self::Link => "Link Fans",
            Self::ArrowLeft => "Back",
            Self::Power => "Exit",
            Self::ChevronDown => "Show Graph",
            Self::ChevronUp => "Hide Graph",
        }
    }

    // Yerelleştirilmiş ekran okuyucu anahtarını döndürür / Returns i18n accessibility key when applicable
    pub fn a11y_key(self) -> Option<&'static str> {
        match self {
            Self::Settings => Some("a11y.settings_button"),
            Self::Link => Some("a11y.link_fans"),
            Self::ArrowLeft => Some("a11y.back_button"),
            Self::Power => Some("a11y.exit_button"),
            Self::ChevronDown | Self::ChevronUp => Some("a11y.curve_toggle_graph"),
            _ => None,
        }
    }
}

// Tema rengiyle boyanmış SVG görüntü bileşeni oluşturur / Builds a theme-tinted SVG Image widget
pub fn tinted_icon(icon: IconId, size: f32, tint: Color32) -> Image<'static> {
    tinted_icon_with_alt(icon, size, tint, icon.alt_label())
}

// Özel yerelleştirilmiş alt metinle SVG görüntü bileşeni üretir / Builds tinted SVG Image with custom alt text
pub fn tinted_icon_with_alt(
    icon: IconId,
    size: f32,
    tint: Color32,
    alt: impl Into<String>,
) -> Image<'static> {
    Image::from_bytes(icon.uri(), icon.bytes())
        .fit_to_exact_size(Vec2::splat(size))
        .tint(tint)
        .alt_text(alt)
}

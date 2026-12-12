use egui::{Color32, Image, Vec2};

// Arayüzde kullanılan tek renkli SVG ikon kimlikleri / Monochrome stroke SVG icon identifiers
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    Logo,
    Dashboard,
    Fan,
    Cpu,
    Gpu,
    Memory,
    Battery,
    Thermometer,
    Shield,
    Lock,
    Unlock,
    Settings,
    Sun,
    Moon,
    Alert,
    Activity,
    Keyboard,
    Refresh,
    WinMinimize,
    WinMaximize,
    WinRestore,
    WinClose,
}

// Test ve doğrulama için tüm ikon listesi / Full icon registry for asset verification
pub const ALL_ICONS: &[IconId] = &[
    IconId::Logo,
    IconId::Dashboard,
    IconId::Fan,
    IconId::Cpu,
    IconId::Gpu,
    IconId::Memory,
    IconId::Battery,
    IconId::Thermometer,
    IconId::Shield,
    IconId::Lock,
    IconId::Unlock,
    IconId::Settings,
    IconId::Sun,
    IconId::Moon,
    IconId::Alert,
    IconId::Activity,
    IconId::Keyboard,
    IconId::Refresh,
    IconId::WinMinimize,
    IconId::WinMaximize,
    IconId::WinRestore,
    IconId::WinClose,
];

impl IconId {
    // İlgili SVG varlık dosya adını döndürür / Returns the asset filename under assets/icons/
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Logo => "logo.svg",
            Self::Dashboard => "dashboard.svg",
            Self::Fan => "fan.svg",
            Self::Cpu => "cpu.svg",
            Self::Gpu => "gpu.svg",
            Self::Memory => "memory.svg",
            Self::Battery => "battery.svg",
            Self::Thermometer => "thermometer.svg",
            Self::Shield => "shield.svg",
            Self::Lock => "lock.svg",
            Self::Unlock => "unlock.svg",
            Self::Settings => "settings.svg",
            Self::Sun => "sun.svg",
            Self::Moon => "moon.svg",
            Self::Alert => "alert.svg",
            Self::Activity => "activity.svg",
            Self::Keyboard => "keyboard.svg",
            Self::Refresh => "refresh.svg",
            Self::WinMinimize => "win_minimize.svg",
            Self::WinMaximize => "win_maximize.svg",
            Self::WinRestore => "win_restore.svg",
            Self::WinClose => "win_close.svg",
        }
    }

    // Egui görüntü önbelleği için benzersiz URI / Unique URI for egui image cache lookup
    pub fn uri(self) -> &'static str {
        match self {
            Self::Logo => "bytes://icons/logo.svg",
            Self::Dashboard => "bytes://icons/dashboard.svg",
            Self::Fan => "bytes://icons/fan.svg",
            Self::Cpu => "bytes://icons/cpu.svg",
            Self::Gpu => "bytes://icons/gpu.svg",
            Self::Memory => "bytes://icons/memory.svg",
            Self::Battery => "bytes://icons/battery.svg",
            Self::Thermometer => "bytes://icons/thermometer.svg",
            Self::Shield => "bytes://icons/shield.svg",
            Self::Lock => "bytes://icons/lock.svg",
            Self::Unlock => "bytes://icons/unlock.svg",
            Self::Settings => "bytes://icons/settings.svg",
            Self::Sun => "bytes://icons/sun.svg",
            Self::Moon => "bytes://icons/moon.svg",
            Self::Alert => "bytes://icons/alert.svg",
            Self::Activity => "bytes://icons/activity.svg",
            Self::Keyboard => "bytes://icons/keyboard.svg",
            Self::Refresh => "bytes://icons/refresh.svg",
            Self::WinMinimize => "bytes://icons/win_minimize.svg",
            Self::WinMaximize => "bytes://icons/win_maximize.svg",
            Self::WinRestore => "bytes://icons/win_restore.svg",
            Self::WinClose => "bytes://icons/win_close.svg",
        }
    }

    // Derleme zamanında gömülen ham SVG baytları / Compile-time embedded SVG bytes
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::Logo => include_bytes!("../../assets/icons/logo.svg"),
            Self::Dashboard => include_bytes!("../../assets/icons/dashboard.svg"),
            Self::Fan => include_bytes!("../../assets/icons/fan.svg"),
            Self::Cpu => include_bytes!("../../assets/icons/cpu.svg"),
            Self::Gpu => include_bytes!("../../assets/icons/gpu.svg"),
            Self::Memory => include_bytes!("../../assets/icons/memory.svg"),
            Self::Battery => include_bytes!("../../assets/icons/battery.svg"),
            Self::Thermometer => include_bytes!("../../assets/icons/thermometer.svg"),
            Self::Shield => include_bytes!("../../assets/icons/shield.svg"),
            Self::Lock => include_bytes!("../../assets/icons/lock.svg"),
            Self::Unlock => include_bytes!("../../assets/icons/unlock.svg"),
            Self::Settings => include_bytes!("../../assets/icons/settings.svg"),
            Self::Sun => include_bytes!("../../assets/icons/sun.svg"),
            Self::Moon => include_bytes!("../../assets/icons/moon.svg"),
            Self::Alert => include_bytes!("../../assets/icons/alert.svg"),
            Self::Activity => include_bytes!("../../assets/icons/activity.svg"),
            Self::Keyboard => include_bytes!("../../assets/icons/keyboard.svg"),
            Self::Refresh => include_bytes!("../../assets/icons/refresh.svg"),
            Self::WinMinimize => include_bytes!("../../assets/icons/win_minimize.svg"),
            Self::WinMaximize => include_bytes!("../../assets/icons/win_maximize.svg"),
            Self::WinRestore => include_bytes!("../../assets/icons/win_restore.svg"),
            Self::WinClose => include_bytes!("../../assets/icons/win_close.svg"),
        }
    }

    // Ekran okuyucular için erişilebilir ikon etiketi / Accessible alt text for icon widgets
    pub fn alt_label(self) -> &'static str {
        match self {
            Self::Logo => "Omen-RS",
            Self::Dashboard => "Dashboard",
            Self::Fan => "Fan",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Memory => "Memory",
            Self::Battery => "Battery",
            Self::Thermometer => "Temperature",
            Self::Shield => "Shield",
            Self::Lock => "Lock",
            Self::Unlock => "Unlock",
            Self::Settings => "Settings",
            Self::Sun => "Light Theme",
            Self::Moon => "Dark Theme",
            Self::Alert => "Alert",
            Self::Activity => "Activity",
            Self::Keyboard => "Keyboard",
            Self::Refresh => "Refresh",
            Self::WinMinimize => "Minimize Window",
            Self::WinMaximize => "Maximize Window",
            Self::WinRestore => "Restore Window",
            Self::WinClose => "Close Window",
        }
    }

    // Yerelleştirilmiş ekran okuyucu anahtarını döndürür / Returns i18n accessibility key when applicable
    pub fn a11y_key(self) -> Option<&'static str> {
        match self {
            Self::WinMinimize => Some("a11y.win_minimize"),
            Self::WinMaximize => Some("a11y.win_maximize"),
            Self::WinRestore => Some("a11y.win_restore"),
            Self::WinClose => Some("a11y.win_close"),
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

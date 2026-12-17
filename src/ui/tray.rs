use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, PostMessageW,
    SetForegroundWindow, TrackPopupMenuEx, HICON, HMENU, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN,
    TPM_RIGHTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_NULL,
};

use crate::config::ThemeConfig;
use crate::model::error::UiError;
use crate::ui::color::Rgba;
use crate::ui::d2d::wide_null;
use crate::ui::state::UiState;
use crate::ui::tray_icon::{create_emblem_icon, tray_icon_size_px};

pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const TRAY_ICON_UID: u32 = 1;
pub const CMD_TOGGLE: usize = 1001;
pub const CMD_FAN_AUTO: usize = 1002;
pub const CMD_MAX_FAN: usize = 1003;
pub const CMD_EXIT: usize = 1004;
const TIP_MAX_UTF16: usize = 127;

// Glyph color for the tray emblem: dark on a light taskbar, light on a dark one
pub fn tray_glyph_color(theme: &ThemeConfig, light_taskbar: bool) -> Rgba {
    let alias = if light_taskbar { "light" } else { "dark" };
    Rgba::from_hex(&theme.palette_for(alias).text_primary)
}

// RAII notification-area icon; removed from the taskbar on drop
pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    tooltip: String,
    installed: bool,
}

impl TrayIcon {
    pub fn install(hwnd: HWND, tooltip: &str, color: Rgba) -> Result<Self, UiError> {
        let hicon = create_emblem_icon(color, tray_icon_size_px())?;
        let tooltip = clamp_utf16(tooltip);
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &notify_data(hwnd, hicon, &tooltip)) }.as_bool() {
            unsafe { let _ = DestroyIcon(hicon); }
            return Err(UiError("Shell_NotifyIconW(NIM_ADD) failed".into()));
        }
        Ok(Self { hwnd, hicon, tooltip, installed: true })
    }

    // Re-registers after Explorer restarted (TaskbarCreated); false when the shell refused
    pub fn re_add(&mut self) -> bool {
        let data = notify_data(self.hwnd, self.hicon, &self.tooltip);
        self.installed = unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool()
            || unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool();
        self.installed
    }

    pub fn update_tooltip(&mut self, tooltip: &str) {
        let tooltip = clamp_utf16(tooltip);
        if !self.installed || self.tooltip == tooltip {
            return;
        }
        let mut data = notify_data(self.hwnd, self.hicon, &tooltip);
        data.uFlags = NIF_TIP;
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            self.tooltip = tooltip;
        }
    }

    pub fn recolor(&mut self, color: Rgba) {
        let Ok(next) = create_emblem_icon(color, tray_icon_size_px()) else { return };
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &notify_data(self.hwnd, next, &self.tooltip)) }.as_bool() {
            let old = std::mem::replace(&mut self.hicon, next);
            unsafe { let _ = DestroyIcon(old); }
        } else {
            unsafe { let _ = DestroyIcon(next); }
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.installed {
            let data = notify_data(self.hwnd, self.hicon, "");
            unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &data); }
        }
        unsafe { let _ = DestroyIcon(self.hicon); }
    }
}

// "omen-rs · CPU 62° · GPU 55°"
pub fn format_tooltip(state: &UiState) -> String {
    let na = state.text("tray.tooltip_na");
    let tel = state.snapshot.as_ref().map(|s| &s.telemetry);
    let cpu = tel.and_then(|t| t.cpu.temp_celsius).map_or_else(|| na.to_string(), |v| format!("{v:.0}°"));
    let gpu = tel.and_then(|t| t.gpu.as_ref()).and_then(|g| g.temp_celsius).map_or_else(|| na.to_string(), |v| format!("{v}°"));
    format!(
        "{} · {} {cpu} · {} {gpu}",
        state.text("tray.tooltip_brand"), state.text("tray.tooltip_cpu"), state.text("tray.tooltip_gpu")
    )
}

pub fn show_context_menu(hwnd: HWND, state: &UiState) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else { return };
    append_item(menu, CMD_TOGGLE, state.text("tray.menu_toggle"));
    append_item(menu, CMD_FAN_AUTO, state.text("tray.menu_fan_auto"));
    append_item(menu, CMD_MAX_FAN, state.text("tray.menu_max_fan"));
    unsafe { let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()); }
    append_item(menu, CMD_EXIT, state.text("tray.menu_exit"));
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let flags = (TPM_RIGHTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON).0;
        let _ = TrackPopupMenuEx(menu, flags, pt.x, pt.y, hwnd, None);
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

fn append_item(menu: HMENU, id: usize, label: &str) {
    let wide = wide_null(label);
    unsafe { let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(wide.as_ptr())); }
}

fn clamp_utf16(text: &str) -> String {
    let mut out = String::new();
    let mut units = 0;
    for ch in text.chars() {
        units += ch.len_utf16();
        if units > TIP_MAX_UTF16 {
            break;
        }
        out.push(ch);
    }
    out
}

fn notify_data(hwnd: HWND, hicon: HICON, tooltip: &str) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_UID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: hicon,
        ..Default::default()
    };
    for (slot, unit) in data.szTip.iter_mut().zip(tooltip.encode_utf16()) {
        *slot = unit;
    }
    data
}

#[cfg(test)]
mod tests {
    use super::clamp_utf16;

    #[test]
    fn tooltip_is_clamped_without_splitting_surrogates() {
        let long = "°".repeat(300);
        assert_eq!(clamp_utf16(&long).encode_utf16().count(), 127);
        let emoji = "a".repeat(126) + "\u{1F525}";
        assert_eq!(clamp_utf16(&emoji).encode_utf16().count(), 126);
    }
}

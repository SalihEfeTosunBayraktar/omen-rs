#![cfg(windows)]

use std::mem::size_of;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
    TrackPopupMenu, HICON, HMENU, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

use crate::ui::tray::{encode_tooltip_utf16, TrayLabels};

pub const TRAY_ICON_UID: u32 = 1;
const MENU_ID_TOGGLE: usize = 1001;
const MENU_ID_FAN_AUTO: usize = 1002;
const MENU_ID_MAX_FAN: usize = 1003;
const MENU_ID_EXIT: usize = 1004;

// Tepsi penceresi ile ana uygulama arasında paylaşılan ipucu ve etiketler / Shared tip & labels
pub struct TraySharedState {
    pub tooltip: String,
    pub labels: TrayLabels,
}

// Tepsi sağ-tık veya sol-tık menü seçimi / Internal tray menu selection before state resolution
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuSelection {
    ToggleWindow,
    TrayLeftClick,
    SetFanAuto,
    SetMaxFan,
    Exit,
}

fn base_notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_UID,
        ..Default::default()
    }
}

// Win32 bildirim alanına tepsi simgesini kaydeder / Registers tray icon in taskbar notification area
pub(crate) unsafe fn add_notify_icon(
    hwnd: HWND, callback_msg: u32, icon: HICON, tooltip: &str,
) -> bool {
    let mut nid = base_notify_data(hwnd);
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = callback_msg;
    nid.hIcon = icon;
    nid.szTip = encode_tooltip_utf16(tooltip);
    Shell_NotifyIconW(NIM_ADD, &nid).as_bool()
}

// Canlı tepsi ipucu metnini günceller / Updates live tray tooltip via NIM_MODIFY
pub(crate) unsafe fn modify_notify_tooltip(hwnd: HWND, tooltip: &str) {
    let mut nid = base_notify_data(hwnd);
    nid.uFlags = NIF_TIP;
    nid.szTip = encode_tooltip_utf16(tooltip);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
}

// Tepsi simgesini bildirim alanından kaldırır / Removes tray icon via NIM_DELETE
pub(crate) unsafe fn delete_notify_icon(hwnd: HWND) {
    let _ = Shell_NotifyIconW(NIM_DELETE, &base_notify_data(hwnd));
}

// İmleç konumunda yerel Win32 sağ-tık tepsi menüsünü gösterir / Shows native Win32 tray popup menu
pub(crate) unsafe fn track_tray_popup_menu(hwnd: HWND, labels: &TrayLabels) -> Option<MenuSelection> {
    let menu = CreatePopupMenu().ok()?;
    populate_menu(menu, labels);
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_RIGHTBUTTON;
    let selected = TrackPopupMenu(menu, flags, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
    // Standart Win32 tepsi menü kapatma adımı / Standard Win32 tray menu dismissal idiom
    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
    map_menu_command(selected.0 as usize)
}

unsafe fn populate_menu(menu: HMENU, labels: &TrayLabels) {
    let append_str = |id: usize, text: &str| {
        let w = to_wide(text);
        let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(w.as_ptr()));
    };
    append_str(MENU_ID_TOGGLE, &labels.toggle);
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    append_str(MENU_ID_FAN_AUTO, &labels.fan_auto);
    append_str(MENU_ID_MAX_FAN, &labels.max_fan);
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    append_str(MENU_ID_EXIT, &labels.exit);
}

fn map_menu_command(cmd_id: usize) -> Option<MenuSelection> {
    match cmd_id {
        MENU_ID_TOGGLE => Some(MenuSelection::ToggleWindow),
        MENU_ID_FAN_AUTO => Some(MenuSelection::SetFanAuto),
        MENU_ID_MAX_FAN => Some(MenuSelection::SetMaxFan),
        MENU_ID_EXIT => Some(MenuSelection::Exit),
        _ => None,
    }
}

// UTF-8 metni NUL sonlandırmalı UTF-16 dilimine çevirir / Converts UTF-8 string to NUL-ended UTF-16
pub fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

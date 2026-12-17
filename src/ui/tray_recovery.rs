use std::sync::atomic::{AtomicU32, Ordering};

use windows::core::w;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, RegisterWindowMessageW, SetTimer};

use crate::ui::tray::{format_tooltip, tray_glyph_color, TrayIcon};
use crate::ui::tray_icon::system_uses_light_theme;
use crate::ui::window::FlyoutApp;

pub const TRAY_RETRY_TIMER_ID: usize = 0x0E11;
const MAX_BACKOFF_EXPONENT: u32 = 16;

static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

// Explorer broadcasts "TaskbarCreated" after it (re)starts; the tray icon must be added again
pub fn register_taskbar_created() {
    let id = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    TASKBAR_CREATED_MSG.store(id, Ordering::Release);
}

pub fn is_taskbar_created(msg: u32) -> bool {
    msg != 0 && msg == TASKBAR_CREATED_MSG.load(Ordering::Acquire)
}

// Exponential backoff: initial * 2^attempt, capped at max
pub fn retry_delay_ms(attempt: u32, initial: u64, max: u64) -> u64 {
    initial.saturating_mul(1u64 << attempt.min(MAX_BACKOFF_EXPONENT)).min(max)
}

pub fn install_tray(app: &FlyoutApp) -> Option<TrayIcon> {
    let color = tray_glyph_color(&app.state.bundle.theme, system_uses_light_theme());
    TrayIcon::install(app.hwnd, &format_tooltip(&app.state), color).ok()
}

pub fn schedule_tray_retry(app: &FlyoutApp) {
    let shell = &app.state.bundle.app.shell;
    let delay = retry_delay_ms(app.tray_retry_attempt, shell.tray_retry_initial_ms, shell.tray_retry_max_ms);
    unsafe { SetTimer(app.hwnd, TRAY_RETRY_TIMER_ID, delay.min(u64::from(u32::MAX)) as u32, None) };
}

// At logon the shell may not be ready yet: keep retrying instead of ever showing the window
pub fn handle_tray_retry_timer(app: &mut FlyoutApp) {
    unsafe { let _ = KillTimer(app.hwnd, TRAY_RETRY_TIMER_ID); }
    if app.tray.is_some() {
        return;
    }
    app.tray = install_tray(app);
    if app.tray.is_some() {
        app.tray_retry_attempt = 0;
    } else {
        app.tray_retry_attempt = app.tray_retry_attempt.saturating_add(1);
        schedule_tray_retry(app);
    }
}

pub fn handle_taskbar_created(app: &mut FlyoutApp) {
    if app.tray.as_mut().is_some_and(TrayIcon::re_add) {
        return;
    }
    app.tray = None;
    app.tray_retry_attempt = 0;
    handle_tray_retry_timer(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_doubles_then_caps_without_overflow() {
        assert_eq!(retry_delay_ms(0, 1000, 30000), 1000);
        assert_eq!(retry_delay_ms(3, 1000, 30000), 8000);
        assert_eq!(retry_delay_ms(5, 1000, 30000), 30000);
        assert_eq!(retry_delay_ms(u32::MAX, u64::MAX, 30000), 30000);
    }

    #[test]
    fn unregistered_message_is_never_taskbar_created() {
        assert!(!is_taskbar_created(0));
    }
}

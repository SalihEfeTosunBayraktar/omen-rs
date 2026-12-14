use std::time::{Duration, Instant};

use egui::ViewportCommand;

#[cfg(windows)]
use crate::ui::tray_win32_wake::hide_main_window;

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindow, GetWindowLongW, IsIconic,
    IsWindow, IsWindowVisible, PostMessageW, SetForegroundWindow, GWL_EXSTYLE, GWL_STYLE,
    GW_HWNDNEXT, GW_OWNER, WM_PAINT, WS_DISABLED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

// Gizleme öncesi odak ve olay kuyruğu durulma süreleri / Pre-hide focus & event settle constants
pub const HIDE_SETTLE_MS: u64 = 20;
pub const HIDE_WAKE_MARGIN_MS: u64 = 20;
pub const FOCUS_YIELD_TIMEOUT_MS: u64 = 150;
#[cfg(windows)]
const FILETIME_TICKS_PER_MS: u64 = 10_000;
#[cfg(windows)]
const MAX_Z_ORDER_WALK: usize = 256;

// İki aşamalı gizleme değerlendirme sonucu / Phase-2 hide settle decision
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideSettleDecision {
    Idle,
    Wait { repaint_after: Duration, retry_yield_focus: bool },
    ReadyToHide,
}

// Pencereyi gizlemeden önce egui/winit zamanlayıcı ve odak durulmasını izleyen saf durum makinesi / Pure hide-settle state machine
#[derive(Debug, Default, Clone, Copy)]
pub struct HideSettleState {
    started_at: Option<Instant>,
}

impl HideSettleState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_pending(&self) -> bool {
        self.started_at.is_some()
    }

    // Sıfır olmayan gecikme egui outstanding=1 çift-kare döngüsünü önler / Non-zero delay avoids egui 2-pass burst
    pub fn initial_repaint_delay() -> Duration {
        Duration::from_millis(HIDE_SETTLE_MS + HIDE_WAKE_MARGIN_MS)
    }

    pub fn arm(&mut self, now: Instant) {
        self.started_at = Some(now);
    }

    pub fn cancel(&mut self) {
        self.started_at = None;
    }

    // Belirtilen anda gizlemenin tamamlanıp tamamlanamayacağına karar verir / Evaluates hide readiness at `now`
    pub fn evaluate(&self, now: Instant, is_foreground: bool) -> HideSettleDecision {
        let Some(started) = self.started_at else {
            return HideSettleDecision::Idle;
        };
        let elapsed = now.saturating_duration_since(started);
        let settle = Duration::from_millis(HIDE_SETTLE_MS);
        let focus_timeout = Duration::from_millis(FOCUS_YIELD_TIMEOUT_MS);
        let still_focused = elapsed < focus_timeout && is_foreground;
        if elapsed < settle || still_focused {
            let wait_ms = settle.saturating_sub(elapsed).as_millis().max(1) as u64
                + HIDE_WAKE_MARGIN_MS;
            return HideSettleDecision::Wait {
                repaint_after: Duration::from_millis(wait_ms),
                retry_yield_focus: still_focused,
            };
        }
        HideSettleDecision::ReadyToHide
    }
}

// Pencerenin şu anda ön plan odağına sahip olup olmadığını bildirir / Checks if window holds foreground focus
#[cfg(windows)]
pub fn is_window_foreground(hwnd_raw: isize) -> bool {
    valid_hwnd(hwnd_raw).is_some_and(|hwnd| unsafe { GetForegroundWindow() == hwnd })
}

#[cfg(not(windows))]
pub fn is_window_foreground(_hwnd_raw: isize) -> bool {
    false
}

// Gizleme öncesi odak bizdeyse arkadaki görünür pencereye devreder / Yields focus before SW_HIDE
#[cfg(windows)]
pub fn yield_focus_before_hide(hwnd_raw: isize) -> bool {
    let Some(hwnd) = valid_hwnd(hwnd_raw) else {
        return false;
    };
    unsafe {
        if GetForegroundWindow() != hwnd {
            return false;
        }
        if let Some(target) = find_next_foreground_window(hwnd) {
            if SetForegroundWindow(target).as_bool() {
                return true;
            }
        }
        let shell = GetShellWindow();
        if !shell.0.is_null() && shell != hwnd && SetForegroundWindow(shell).as_bool() {
            return true;
        }
        let desktop = GetDesktopWindow();
        !desktop.0.is_null() && desktop != hwnd && SetForegroundWindow(desktop).as_bool()
    }
}

#[cfg(not(windows))]
pub fn yield_focus_before_hide(_hwnd_raw: isize) -> bool {
    false
}

// Pencereyi gizler; Windows'ta egui request_repaint_of tetiklememek için SW_HIDE + WM_PAINT kullanır / Hides window without egui repaint_of
pub fn hide_viewport_and_settle(main_hwnd: isize, ctx: &egui::Context) {
    #[cfg(windows)]
    if hide_main_window(main_hwnd) {
        let _ = post_hidden_paint_flush(main_hwnd);
        return;
    }
    #[cfg(not(windows))]
    let _ = main_hwnd;
    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
}

// Gizli pencerede takılı ControlFlow::Poll döngüsünü Wait'e döndürmek için WM_PAINT yollar / Posts WM_PAINT to settle Wait
#[cfg(windows)]
pub fn post_hidden_paint_flush(main_hwnd: isize) -> bool {
    let Some(hwnd) = valid_hwnd(main_hwnd) else {
        return false;
    };
    unsafe { PostMessageW(hwnd, WM_PAINT, WPARAM(0), LPARAM(0)).is_ok() }
}

#[cfg(not(windows))]
pub fn post_hidden_paint_flush(_main_hwnd: isize) -> bool {
    false
}

// Ana pencere UI iş parçacığının toplam CPU süresini (ms) okur / Reads UI thread cumulative CPU time (ms)
#[cfg(windows)]
pub fn read_window_thread_cpu_ms(main_hwnd: isize) -> Option<u64> {
    let hwnd = valid_hwnd(main_hwnd)?;
    unsafe {
        let tid = windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None);
        if tid == 0 {
            return None;
        }
        let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, tid).ok()?;
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let ok = GetThreadTimes(handle, &mut c, &mut e, &mut k, &mut u).is_ok();
        let _ = CloseHandle(handle);
        ok.then(|| filetime_to_ms(k) + filetime_to_ms(u))
    }
}

#[cfg(not(windows))]
pub fn read_window_thread_cpu_ms(_main_hwnd: isize) -> Option<u64> {
    None
}

#[cfg(windows)]
fn valid_hwnd(raw: isize) -> Option<HWND> {
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut c_void);
    unsafe { IsWindow(hwnd).as_bool() }.then_some(hwnd)
}

#[cfg(windows)]
fn filetime_to_ms(ft: FILETIME) -> u64 {
    (((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)) / FILETIME_TICKS_PER_MS
}

#[cfg(windows)]
unsafe fn find_next_foreground_window(hwnd: HWND) -> Option<HWND> {
    let mut cur = GetWindow(hwnd, GW_HWNDNEXT).ok()?;
    for _ in 0..MAX_Z_ORDER_WALK {
        if cur.0.is_null() {
            break;
        }
        let style = GetWindowLongW(cur, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(cur, GWL_EXSTYLE) as u32;
        let owned = GetWindow(cur, GW_OWNER).is_ok_and(|o| !o.0.is_null());
        let eligible = cur != hwnd
            && IsWindowVisible(cur).as_bool()
            && !IsIconic(cur).as_bool()
            && (style & WS_DISABLED.0) == 0
            && (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0)) == 0
            && !owned;
        if eligible {
            return Some(cur);
        }
        cur = GetWindow(cur, GW_HWNDNEXT).ok()?;
    }
    None
}

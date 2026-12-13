#![cfg(windows)]

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    InvalidateRect, RedrawWindow, HRGN, RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow,
    SetWindowPos, ShowWindow, ShowWindowAsync, GWL_EXSTYLE, GW_OWNER, HWND_TOP, HWND_TOPMOST,
    SHOW_WINDOW_CMD, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNA, SW_SHOWNOACTIVATE,
    WS_EX_TOOLWINDOW,
};

const TITLE_BUF_LEN: usize = 256;
const CLASS_BUF_LEN: usize = 128;
const IGNORED_HELPER_CLASSES: [&str; 3] = ["IME", "MSCTFIME UI", "Winit Thread Event Target"];

struct EnumMainWindowCtx<'a> {
    expected_title: &'a str,
    exact_match: isize,
    fallback_match: isize,
}

// Geçerli UI iş parçacığındaki ana uygulama penceresinin HWND değerini bulur / Finds UI thread main HWND
pub fn find_main_window_hwnd(expected_title: &str) -> isize {
    let mut ctx = EnumMainWindowCtx {
        expected_title,
        exact_match: 0,
        fallback_match: 0,
    };
    unsafe {
        let tid = GetCurrentThreadId();
        let lparam = LPARAM((&mut ctx as *mut EnumMainWindowCtx<'_>) as isize);
        let _ = EnumThreadWindows(tid, Some(enum_thread_window_proc), lparam);
    }
    if ctx.exact_match != 0 {
        ctx.exact_match
    } else {
        ctx.fallback_match
    }
}

// Ana pencerenin gizli (SW_HIDE) veya simge durumunda (iconic) olup olmadığını bildirir / Checks hidden or iconic
pub fn is_hwnd_hidden_or_iconic(main_hwnd: isize) -> bool {
    let Some(hwnd) = valid_hwnd(main_hwnd) else {
        return false;
    };
    unsafe { !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() }
}

// Gizli veya simge durumundaki ana pencereyi Win32 ile uyandırır ve çerçeveyi tazeler / Wakes hidden Win32 window
pub fn wake_main_window(main_hwnd: isize, bring_to_front: bool) -> bool {
    let Some(hwnd) = valid_hwnd(main_hwnd) else {
        return false;
    };
    unsafe {
        let same_thread = GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId();
        let visible = IsWindowVisible(hwnd).as_bool();
        let iconic = IsIconic(hwnd).as_bool();
        let cmd = match (bring_to_front, iconic, visible) {
            (true, true, _) => Some(SW_RESTORE),
            (true, false, false) => Some(SW_SHOW),
            (false, true, _) => Some(SW_SHOWNOACTIVATE),
            (false, false, false) => Some(SW_SHOWNA),
            _ => None,
        };
        if let Some(show_cmd) = cmd {
            show_window_safe(hwnd, show_cmd, same_thread);
        }
        if bring_to_front {
            let _ = SetForegroundWindow(hwnd);
        }
        refresh_window_surface(hwnd, bring_to_front, true);
    }
    true
}

// Çapraz iş parçacığında ShowWindowAsync kullanarak Drop kilitlenmesini önler / Cross-thread async show
unsafe fn show_window_safe(hwnd: HWND, cmd: SHOW_WINDOW_CMD, same_thread: bool) {
    if same_thread {
        let _ = ShowWindow(hwnd, cmd);
    } else {
        let _ = ShowWindowAsync(hwnd, cmd);
    }
}

// DWM ve WGL takas zincirini zorla tazeleyerek siyah pencereyi önler / Forces DWM & WGL frame refresh
pub fn force_window_frame_refresh(main_hwnd: isize) -> bool {
    let Some(hwnd) = valid_hwnd(main_hwnd) else {
        return false;
    };
    unsafe {
        refresh_window_surface(hwnd, false, false);
    }
    true
}

// Pencere görünürlüğünde SWP_FRAMECHANGED + RedrawWindow uygular / Revalidates DWM/WGL surface
unsafe fn refresh_window_surface(hwnd: HWND, bring_to_front: bool, show_window: bool) {
    let same_thread = GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId();
    let mut swp = SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED;
    if show_window {
        swp |= SWP_SHOWWINDOW;
    }
    if !bring_to_front {
        swp |= SWP_NOACTIVATE | SWP_NOZORDER;
    }
    if !same_thread {
        swp |= SWP_ASYNCWINDOWPOS;
    }
    let z_order = if bring_to_front { HWND_TOPMOST } else { HWND_TOP };
    let _ = SetWindowPos(hwnd, z_order, 0, 0, 0, 0, swp);
    let mut rdw = RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN;
    if same_thread {
        rdw |= RDW_UPDATENOW;
    }
    let _ = RedrawWindow(hwnd, None, HRGN::default(), rdw);
}

// Görünür pencere için hemen WM_PAINT kuyruklayarak eframe döngüsünü uyandırır / Forces immediate WM_PAINT
pub fn invalidate_main_window(main_hwnd: isize) -> bool {
    let Some(hwnd) = valid_hwnd(main_hwnd) else {
        return false;
    };
    unsafe {
        let _ = InvalidateRect(hwnd, None, BOOL(0));
    }
    true
}

// Arka plan tepsi komutu sonrası geçici uyandırılan pencereyi tekrar gizler / Re-hides window via SW_HIDE
pub fn hide_main_window(main_hwnd: isize) -> bool {
    let Some(hwnd) = valid_hwnd(main_hwnd) else {
        return false;
    };
    unsafe {
        let same_thread = GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId();
        show_window_safe(hwnd, SW_HIDE, same_thread);
    }
    true
}

fn valid_hwnd(raw: isize) -> Option<HWND> {
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut c_void);
    if unsafe { IsWindow(hwnd).as_bool() } {
        Some(hwnd)
    } else {
        None
    }
}

unsafe extern "system" fn enum_thread_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    catch_unwind(AssertUnwindSafe(|| inspect_thread_window(hwnd, lparam))).unwrap_or(BOOL(1))
}

unsafe fn inspect_thread_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    let ctx = &mut *(lparam.0 as *mut EnumMainWindowCtx<'_>);
    if has_owner(hwnd) {
        return BOOL(1);
    }
    let title = read_window_text(hwnd);
    if !ctx.expected_title.is_empty() && title == ctx.expected_title {
        ctx.exact_match = hwnd.0 as isize;
        return BOOL(0);
    }
    if !is_tool_window(hwnd) && ctx.fallback_match == 0 && is_eligible_fallback_window(hwnd) {
        ctx.fallback_match = hwnd.0 as isize;
    }
    BOOL(1)
}

unsafe fn has_owner(hwnd: HWND) -> bool {
    GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null())
}

unsafe fn is_tool_window(hwnd: HWND) -> bool {
    (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0) != 0
}

unsafe fn is_eligible_fallback_window(hwnd: HWND) -> bool {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return false;
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return false;
    }
    let class_name = read_class_name(hwnd);
    !IGNORED_HELPER_CLASSES.contains(&class_name.as_str())
}

unsafe fn read_window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; TITLE_BUF_LEN];
    let len = GetWindowTextW(hwnd, &mut buf);
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn read_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; CLASS_BUF_LEN];
    let len = GetClassNameW(hwnd, &mut buf);
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use omen_rs::config::{ConfigLoader, FlyoutConfig, UserSettings};
use omen_rs::ui::flyout_dismiss::FlyoutDismissGuard;
use omen_rs::ui::flyout_win32::{
    apply_flyout_border_color, apply_flyout_window_style, compute_flyout_origin,
    position_flyout_bottom_right, rgb_to_colorref, scale_logical_to_physical, WorkArea,
};
use omen_rs::ui::hide_settle::{
    is_window_foreground, post_hidden_paint_flush, read_window_thread_cpu_ms,
    yield_focus_before_hide, HideSettleDecision, HideSettleState, FOCUS_YIELD_TIMEOUT_MS,
    HIDE_SETTLE_MS,
};
use omen_rs::ui::state::{UiState, WorkerHandle};
use omen_rs::ui::tray::{route_tray_event, TrayEvent};
use omen_rs::ui::tray_bridge::TrayBridge;

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
}

#[test]
fn compute_flyout_origin_anchors_bottom_right_across_monitor_layouts() {
    // Standart 1920x1080 alt görev çubuğu / Standard 1080p bottom taskbar
    let standard = WorkArea { left: 0, top: 0, right: 1920, bottom: 1040 };
    assert_eq!(compute_flyout_origin(standard, 404, 316, 12), (1504, 712));

    // Sol görev çubuğu / Left taskbar work area
    let left_bar = WorkArea { left: 64, top: 0, right: 1920, bottom: 1080 };
    assert_eq!(compute_flyout_origin(left_bar, 404, 316, 12), (1504, 752));

    // Üst görev çubuğu / Top taskbar work area
    let top_bar = WorkArea { left: 0, top: 48, right: 1920, bottom: 1080 };
    assert_eq!(compute_flyout_origin(top_bar, 404, 316, 12), (1504, 752));

    // Pozitif ikinci monitör ofseti / Multi-monitor positive offset
    let right_mon = WorkArea { left: 1920, top: 0, right: 4480, bottom: 1400 };
    assert_eq!(compute_flyout_origin(right_mon, 404, 536, 12), (4064, 852));

    // Negatif sol monitör ofseti / Multi-monitor negative offset
    let left_mon = WorkArea { left: -1920, top: 0, right: 0, bottom: 1040 };
    assert_eq!(compute_flyout_origin(left_mon, 404, 316, 12), (-416, 712));

    // Çok küçük ekran kırpması / Tiny screen clamps to left+margin, top+margin
    let tiny = WorkArea { left: 10, top: 20, right: 300, bottom: 220 };
    assert_eq!(compute_flyout_origin(tiny, 404, 548, 12), (22, 32));
}

#[test]
fn rgb_to_colorref_uses_win32_bbggrr_byte_order() {
    assert_eq!(rgb_to_colorref(0x12, 0x34, 0x56), 0x0056_3412);
    assert_eq!(rgb_to_colorref(0xFF, 0x00, 0x00), 0x0000_00FF);
    assert_eq!(rgb_to_colorref(0x00, 0xFF, 0x00), 0x0000_FF00);
    assert_eq!(rgb_to_colorref(0x00, 0x00, 0xFF), 0x00FF_0000);
    assert_eq!(rgb_to_colorref(0x00, 0x00, 0x00), 0x0000_0000);
    assert_eq!(rgb_to_colorref(0xFF, 0xFF, 0xFF), 0x00FF_FFFF);
}

#[test]
fn scale_logical_to_physical_handles_dpi_and_invalid_inputs() {
    assert_eq!(scale_logical_to_physical(12.0, 1.0), 12);
    assert_eq!(scale_logical_to_physical(12.0, 1.25), 15);
    assert_eq!(scale_logical_to_physical(404.0, 1.5), 606);
    assert_eq!(scale_logical_to_physical(0.0, 1.5), 0);
    assert_eq!(scale_logical_to_physical(-10.0, 1.5), 0);
    assert_eq!(scale_logical_to_physical(f32::NAN, 1.5), 0);
}

#[test]
fn dismiss_guard_respects_grace_period_after_focus() {
    let mut guard = FlyoutDismissGuard::new();
    let t0 = Instant::now();
    guard.on_shown(t0);

    // Odak kazanılınca gizlenmez / Never hides while focused
    assert!(!guard.should_auto_hide(true, t0 + Duration::from_millis(50), 250, 650));

    // Bekleme süresi dolmadan odak kaybı gizlemez / Blur before grace does not hide
    assert!(!guard.should_auto_hide(false, t0 + Duration::from_millis(249), 250, 650));

    // Bekleme süresi dolunca odak kaybı gizler / Blur at/after grace hides
    assert!(guard.should_auto_hide(false, t0 + Duration::from_millis(250), 250, 650));
    assert!(guard.should_auto_hide(false, t0 + Duration::from_millis(400), 250, 650));
}

#[test]
fn dismiss_guard_hides_on_unfocused_timeout_when_focus_never_arrives() {
    let mut guard = FlyoutDismissGuard::new();
    let t0 = Instant::now();
    guard.on_shown(t0);

    // Hiç odaklanmadıysa kısa grace değil unfocused_timeout geçerlidir / Uses longer timeout
    assert!(!guard.should_auto_hide(false, t0 + Duration::from_millis(250), 250, 650));
    assert!(!guard.should_auto_hide(false, t0 + Duration::from_millis(649), 250, 650));
    assert!(guard.should_auto_hide(false, t0 + Duration::from_millis(650), 250, 650));
}

#[test]
fn dismiss_guard_debounces_tray_reopen_inside_window_and_resets_on_reopen() {
    let mut guard = FlyoutDismissGuard::new();
    let t0 = Instant::now();
    assert!(!guard.should_suppress_tray_reopen(t0, 260));

    guard.on_shown(t0);
    assert!(!guard.should_auto_hide(true, t0 + Duration::from_millis(300), 250, 650));
    let hidden_at = t0 + Duration::from_millis(500);
    guard.on_hidden(hidden_at);

    // Debounce penceresi içinde sıçrama bastırılır / Suppressed inside debounce window
    assert!(guard.should_suppress_tray_reopen(hidden_at, 260));
    assert!(guard.should_suppress_tray_reopen(hidden_at + Duration::from_millis(259), 260));

    // Pencere dışında yeniden açılış serbesttir / Allowed at and after debounce window
    let reopen_at = hidden_at + Duration::from_millis(260);
    assert!(!guard.should_suppress_tray_reopen(reopen_at, 260));
    assert!(!guard.should_suppress_tray_reopen(reopen_at + Duration::from_millis(100), 260));

    // Yeniden açılış seen_focused bayrağını sıfırlamalı / Reopen resets seen_focused
    guard.on_shown(reopen_at);
    assert!(!guard.should_auto_hide(false, reopen_at + Duration::from_millis(300), 250, 650));
    assert!(guard.should_auto_hide(false, reopen_at + Duration::from_millis(650), 250, 650));
}

#[test]
fn flyout_config_and_layout_tokens_load_and_validate() {
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config should load");
    assert_eq!(bundle.app.flyout.dismiss_grace_ms, 250);
    assert_eq!(bundle.app.flyout.unfocused_timeout_ms, 650);
    assert_eq!(bundle.app.flyout.reopen_debounce_ms, 260);

    let layout = &bundle.theme.layout;
    assert_eq!(layout.flyout_width, 404.0);
    assert_eq!(layout.flyout_margin_px, 12.0);
    assert_eq!(layout.flyout_header_height, 38.0);
    assert_eq!(layout.flyout_height_compact, 326.0);
    assert_eq!(layout.flyout_height_manual, 416.0);
    assert_eq!(layout.flyout_height_curve_collapsed, 368.0);
    assert_eq!(layout.flyout_height_curve, 558.0);
    assert_eq!(layout.flyout_height_settings, 690.0);
    assert_eq!(layout.flyout_banner_extra_px, 46.0);

    let bad_zero = FlyoutConfig { dismiss_grace_ms: 0, ..FlyoutConfig::default() };
    assert!(bad_zero.validate().is_err());

    let bad_order = FlyoutConfig {
        dismiss_grace_ms: 500,
        unfocused_timeout_ms: 400,
        reopen_debounce_ms: 260,
    };
    assert!(bad_order.validate().is_err());

    bundle.theme.layout.flyout_width = 0.0;
    assert!(bundle.theme.validate().is_err());
}

#[test]
fn tray_bridge_suppresses_bounce_only_for_tray_click_not_explicit_menu_show() {
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config should load");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    let mut state = UiState::new(bundle);
    let ctx = egui::Context::default();
    let mut bridge = TrayBridge::new(&state, &ctx, false);
    let (cmd_tx, _cmd_rx) = mpsc::channel();
    let (_evt_tx, evt_rx) = mpsc::channel();
    let worker = WorkerHandle::from_channels(cmd_tx, evt_rx, Arc::new(AtomicBool::new(false)));

    let hide = route_tray_event(&mut state, TrayEvent::HideWindow);
    bridge.apply_dispatch(&ctx, &worker, &hide);
    assert!(bridge.is_pending_hide() && !bridge.is_hidden());
    let settled_at = Instant::now() + Duration::from_millis(HIDE_SETTLE_MS + 5);
    assert!(bridge.complete_pending_hide_at(&ctx, &worker, settled_at));
    assert!(bridge.is_hidden() && !bridge.is_pending_hide());

    // Anlık sol-tık tepsi sıçraması bastırılır / Immediate tray-click reopen is suppressed
    let tray_click = route_tray_event(&mut state, TrayEvent::ShowFromTrayClick);
    assert!(tray_click.reveal_window && tray_click.from_tray_click);
    bridge.apply_dispatch(&ctx, &worker, &tray_click);
    assert!(bridge.is_hidden());

    // Sağ-tık menü "Göster / Gizle" her zaman açar / Explicit menu ShowWindow is never suppressed
    let explicit_show = route_tray_event(&mut state, TrayEvent::ShowWindow);
    assert!(explicit_show.reveal_window && !explicit_show.from_tray_click);
    bridge.apply_dispatch(&ctx, &worker, &explicit_show);
    assert!(!bridge.is_hidden());
}

#[test]
fn two_phase_hide_arms_pending_cancels_on_show_and_completes_after_settle() {
    let mut bundle = ConfigLoader::load_from_dir(&config_dir()).expect("config should load");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    let mut state = UiState::new(bundle);
    let ctx = egui::Context::default();
    let mut bridge = TrayBridge::new(&state, &ctx, false);
    let (cmd_tx, _cmd_rx) = mpsc::channel();
    let (_evt_tx, evt_rx) = mpsc::channel();
    let worker = WorkerHandle::from_channels(cmd_tx, evt_rx, Arc::new(AtomicBool::new(false)));

    assert!(!bridge.is_hidden() && !bridge.is_pending_hide() && !bridge.should_skip_repaint_schedule());

    // Aşama 1: gizleme isteği pending_hide kurar ve repaint planlamasını durdurur / Phase 1 arms pending_hide
    let hide = route_tray_event(&mut state, TrayEvent::HideWindow);
    bridge.apply_dispatch(&ctx, &worker, &hide);
    assert!(bridge.is_pending_hide() && !bridge.is_hidden());
    assert!(worker.is_window_hidden() && bridge.should_skip_repaint_schedule());

    // Bekleme penceresinde yeniden gösterim pending_hide'ı temizce iptal eder / Show cancels pending_hide
    let show = route_tray_event(&mut state, TrayEvent::ShowWindow);
    bridge.apply_dispatch(&ctx, &worker, &show);
    assert!(!bridge.is_pending_hide() && !bridge.is_hidden());
    assert!(!worker.is_window_hidden() && !bridge.should_skip_repaint_schedule());

    // Yeniden gizle: süre dolmadan önce beklemede kalır, süre dolunca tamamen gizlenir / Settles into hidden
    bridge.apply_dispatch(&ctx, &worker, &hide);
    assert!(bridge.complete_pending_hide_at(&ctx, &worker, Instant::now()));
    assert!(bridge.is_pending_hide() && !bridge.is_hidden());
    let after_settle = Instant::now() + Duration::from_millis(HIDE_SETTLE_MS + 5);
    assert!(bridge.complete_pending_hide_at(&ctx, &worker, after_settle));
    assert!(!bridge.is_pending_hide() && bridge.is_hidden() && bridge.should_skip_repaint_schedule());
    assert!(!bridge.complete_pending_hide_at(&ctx, &worker, after_settle));
}

#[test]
fn hide_settle_state_waits_for_settle_and_foreground_focus_yield() {
    let mut settle = HideSettleState::new();
    let t0 = Instant::now();
    assert_eq!(settle.evaluate(t0, false), HideSettleDecision::Idle);

    settle.arm(t0);
    assert!(settle.is_pending());
    assert!(matches!(
        settle.evaluate(t0 + Duration::from_millis(HIDE_SETTLE_MS - 1), false),
        HideSettleDecision::Wait { retry_yield_focus: false, .. }
    ));
    // Süre dolsa bile odak hala bizdeyse odak devri beklenir / Waits while foreground until timeout
    assert!(matches!(
        settle.evaluate(t0 + Duration::from_millis(HIDE_SETTLE_MS + 10), true),
        HideSettleDecision::Wait { retry_yield_focus: true, .. }
    ));
    assert_eq!(
        settle.evaluate(t0 + Duration::from_millis(HIDE_SETTLE_MS), false),
        HideSettleDecision::ReadyToHide
    );
    assert_eq!(
        settle.evaluate(t0 + Duration::from_millis(FOCUS_YIELD_TIMEOUT_MS), true),
        HideSettleDecision::ReadyToHide
    );
    settle.cancel();
    assert!(!settle.is_pending());
    assert_eq!(settle.evaluate(t0, false), HideSettleDecision::Idle);
}

#[test]
fn flyout_win32_helpers_reject_null_hwnd() {
    assert!(!apply_flyout_window_style(0, (50, 43, 66)));
    assert!(!apply_flyout_border_color(0, (50, 43, 66)));
    assert!(!position_flyout_bottom_right(0, 404, 316, 12));
    assert!(!is_window_foreground(0));
    assert!(!yield_focus_before_hide(0));
    assert!(!post_hidden_paint_flush(0));
    assert!(read_window_thread_cpu_ms(0).is_none());
}

#[cfg(windows)]
mod win32_live_flyout {
    use std::mem::size_of;
    use std::time::{SystemTime, UNIX_EPOCH};

    use omen_rs::ui::flyout_win32::{
        apply_flyout_border_color, apply_flyout_window_style, position_flyout_bottom_right,
    };
    use omen_rs::ui::tray_win32_wake::{
        find_main_window_hwnd, hide_main_window, wake_main_window,
    };
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, GetWindowRect,
        RegisterClassExW, UnregisterClassW, GWL_EXSTYLE, HMENU, WNDCLASSEXW, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    struct TestWindowGuard {
        hwnd: HWND,
        hinstance: HINSTANCE,
        class_w: Vec<u16>,
    }

    impl Drop for TestWindowGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
                let _ = UnregisterClassW(PCWSTR(self.class_w.as_ptr()), self.hinstance);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn to_wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn create_test_window(tag: &str) -> (TestWindowGuard, String) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let class_w = to_wide(&format!("OmenRsFlyoutTestCls_{tag}_{nonce}"));
        let title = format!("OmenRsFlyoutTestTitle_{tag}_{nonce}");
        let title_w = to_wide(&title);
        unsafe {
            let module = GetModuleHandleW(PCWSTR::null()).expect("module handle");
            let hinstance = HINSTANCE(module.0);
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance,
                lpszClassName: PCWSTR(class_w.as_ptr()),
                ..Default::default()
            };
            assert_ne!(RegisterClassExW(&wc), 0, "RegisterClassExW must succeed");
            let hwnd = CreateWindowExW(
                WS_EX_APPWINDOW | WS_EX_TOPMOST,
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_POPUP,
                0,
                0,
                404,
                316,
                HWND::default(),
                HMENU::default(),
                hinstance,
                None,
            )
            .expect("CreateWindowExW must succeed");
            (TestWindowGuard { hwnd, hinstance, class_w }, title)
        }
    }

    #[test]
    fn flyout_style_sets_toolwindow_and_preserves_exact_title_hwnd_lookup() {
        let (guard, title) = create_test_window("style");
        let raw = guard.hwnd.0 as isize;

        assert!(apply_flyout_window_style(raw, (0x32, 0x2B, 0x42)));
        let ex_style = unsafe { GetWindowLongPtrW(guard.hwnd, GWL_EXSTYLE) as u32 };
        assert_ne!(ex_style & WS_EX_TOOLWINDOW.0, 0, "WS_EX_TOOLWINDOW must be set");
        assert_eq!(ex_style & WS_EX_APPWINDOW.0, 0, "WS_EX_APPWINDOW must be cleared");

        // WS_EX_TOOLWINDOW set edildikten sonra da başlıkla bulunabilmeli / Exact title still matches
        assert_eq!(find_main_window_hwnd(&title), raw);

        // Kenarlık rengi ve sağ alt konumlandırma çalışmalı / Border update & bottom-right anchor
        assert!(apply_flyout_border_color(raw, (0xD1, 0xD9, 0xE6)));
        assert!(position_flyout_bottom_right(raw, 404, 316, 12));
        let mut rect = RECT::default();
        unsafe { GetWindowRect(guard.hwnd, &mut rect).expect("GetWindowRect must succeed") };
        assert_eq!(rect.right - rect.left, 404);
        assert_eq!(rect.bottom - rect.top, 316);

        // Görünür uyandırma en üst katman (topmost) bayrağını uygulamalı / Visible wake applies topmost
        assert!(wake_main_window(raw, true));
        let ex_after = unsafe { GetWindowLongPtrW(guard.hwnd, GWL_EXSTYLE) as u32 };
        assert_ne!(ex_after & WS_EX_TOPMOST.0, 0, "flyout must be topmost when shown");
        assert!(hide_main_window(raw));
    }
}

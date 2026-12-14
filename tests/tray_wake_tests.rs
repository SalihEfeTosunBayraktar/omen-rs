use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use omen_rs::config::{ConfigLoader, UserSettings};
use omen_rs::ui::hide_settle::HIDE_SETTLE_MS;
use omen_rs::ui::state::{UiState, WorkerCommand, WorkerHandle};
use omen_rs::ui::tray::{route_tray_event, TrayEvent};
use omen_rs::ui::tray_bridge::{resolve_start_minimized, TrayBridge};

fn build_ui_state() -> UiState {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
    let mut bundle = ConfigLoader::load_from_dir(&dir).expect("config should load");
    bundle.user_settings = UserSettings::from_defaults(&bundle.app);
    UiState::new(bundle)
}

#[test]
fn tray_bridge_syncs_hidden_flag_and_worker_on_show_hide_exit() {
    let mut state = build_ui_state();
    let ctx = egui::Context::default();
    let mut bridge = TrayBridge::new(&state, &ctx, false);
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (_evt_tx, evt_rx) = mpsc::channel();
    let worker_flag = Arc::new(AtomicBool::new(false));
    let worker = WorkerHandle::from_channels(cmd_tx, evt_rx, worker_flag);

    assert!(!bridge.is_hidden() && !worker.is_window_hidden());

    // Gizleme komutu önce pending_hide kurar, durulma sonrası köprüyü gizler / 2-phase hide syncs flags
    let hide_dispatch = route_tray_event(&mut state, TrayEvent::HideWindow);
    bridge.apply_dispatch(&ctx, &worker, &hide_dispatch);
    assert!(bridge.is_pending_hide() && !bridge.is_hidden() && worker.is_window_hidden());
    let settled = Instant::now() + Duration::from_millis(HIDE_SETTLE_MS + 5);
    assert!(bridge.complete_pending_hide_at(&ctx, &worker, settled));
    assert!(bridge.is_hidden() && !bridge.is_pending_hide() && worker.is_window_hidden());

    // Gösterme komutu pencereyi açmalı ve RefreshNow göndermelidir / Show clears flag and refreshes
    let show_dispatch = route_tray_event(&mut state, TrayEvent::ShowWindow);
    bridge.apply_dispatch(&ctx, &worker, &show_dispatch);
    assert!(!bridge.is_hidden() && !worker.is_window_hidden());
    assert_eq!(cmd_rx.try_recv().ok(), Some(WorkerCommand::RefreshNow));

    // Gizliyken Çıkış bayrağı temizleyerek kapanış döngüsünü açmalıdır / Exit clears hidden state
    bridge.apply_dispatch(&ctx, &worker, &hide_dispatch);
    let settled2 = Instant::now() + Duration::from_millis(HIDE_SETTLE_MS + 5);
    assert!(bridge.complete_pending_hide_at(&ctx, &worker, settled2));
    assert!(bridge.is_hidden() && worker.is_window_hidden());
    let exit_dispatch = route_tray_event(&mut state, TrayEvent::Exit);
    bridge.apply_dispatch(&ctx, &worker, &exit_dispatch);
    assert!(!bridge.is_hidden() && !bridge.is_pending_hide() && !worker.is_window_hidden());
}

#[test]
fn resolve_start_minimized_truth_table_respects_cli_user_and_screenshot() {
    // Normal açılış kullanıcı ayarını izler / Normal launch honors user_setting
    assert!(resolve_start_minimized(false, false, true, false));
    assert!(!resolve_start_minimized(false, false, false, false));
    // --show her koşulda görünür açar / --show overrides both user_setting and --minimized
    assert!(!resolve_start_minimized(false, true, true, false));
    assert!(!resolve_start_minimized(true, true, true, false));
    // --minimized kullanıcı ayarını gizli açılış lehine ezer / --minimized forces hidden
    assert!(resolve_start_minimized(true, false, false, false));
    assert!(resolve_start_minimized(true, false, true, false));
    // --screenshot her zaman görünür başlar / --screenshot always forces visible
    assert!(!resolve_start_minimized(true, false, true, true));
    assert!(!resolve_start_minimized(false, false, true, true));
}

#[test]
fn tray_bridge_redraw_burst_counts_down_and_rearms_on_show_window() {
    let mut state = build_ui_state();
    let ctx = egui::Context::default();
    let mut bridge = TrayBridge::new_for_launch(&state, &ctx, false, false);
    let (cmd_tx, _cmd_rx) = mpsc::channel();
    let (_evt_tx, evt_rx) = mpsc::channel();
    let worker = WorkerHandle::from_channels(cmd_tx, evt_rx, Arc::new(AtomicBool::new(false)));

    // Görünür açılışta 4 -> 3 -> 2 -> 1 -> 0 sayacı boşalır / Visible launch drains 4-frame burst
    assert_eq!(bridge.force_redraw_frames_remaining(), 4);
    for expected in [3, 2, 1, 0] {
        assert!(bridge.consume_force_redraw_frame());
        assert_eq!(bridge.force_redraw_frames_remaining(), expected);
    }
    assert!(!bridge.consume_force_redraw_frame());

    // Gizleme sayacı sıfırlar, gösterme yeniden 4 kare kurar / Hide clears, show re-arms burst
    let hide_dispatch = route_tray_event(&mut state, TrayEvent::HideWindow);
    bridge.apply_dispatch(&ctx, &worker, &hide_dispatch);
    assert_eq!(bridge.force_redraw_frames_remaining(), 0);
    let show_dispatch = route_tray_event(&mut state, TrayEvent::ShowWindow);
    bridge.apply_dispatch(&ctx, &worker, &show_dispatch);
    assert_eq!(bridge.force_redraw_frames_remaining(), 4);
    for expected in [3, 2, 1, 0] {
        assert!(bridge.consume_force_redraw_frame());
        assert_eq!(bridge.force_redraw_frames_remaining(), expected);
    }
    assert!(!bridge.consume_force_redraw_frame());
}

#[cfg(windows)]
mod win32_live_wake {
    use std::mem::size_of;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use omen_rs::ui::tray::TrayLabels;
    use omen_rs::ui::tray_icon::build_tray_icon_rgba;
    use omen_rs::ui::tray_win32::{Win32TrayHandle, Win32TrayWakeRefs};
    use omen_rs::ui::tray_win32_wake::{
        find_main_window_hwnd, force_window_frame_refresh, hide_main_window,
        invalidate_main_window, is_hwnd_hidden_or_iconic, wake_main_window,
    };
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, IsIconic, IsWindowVisible,
        RegisterClassExW, ShowWindow, UnregisterClassW, HMENU, SW_HIDE, SW_MINIMIZE,
        WINDOW_EX_STYLE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
    };

    use super::build_ui_state;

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

    unsafe extern "system" fn test_wnd_proc(
        hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn to_wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn create_hidden_test_window(tag: &str) -> (TestWindowGuard, String) {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let class_w = to_wide(&format!("OmenRsWakeTestCls_{tag}_{nonce}"));
        let title = format!("OmenRsWakeTestTitle_{tag}_{nonce}");
        let title_w = to_wide(&title);
        unsafe {
            let module = GetModuleHandleW(PCWSTR::null()).expect("module handle");
            let hinstance = HINSTANCE(module.0);
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hinstance,
                lpszClassName: PCWSTR(class_w.as_ptr()),
                ..Default::default()
            };
            assert_ne!(RegisterClassExW(&wc), 0, "RegisterClassExW must succeed");
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                100, 100, 320, 200,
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
    fn win32_wake_restores_hidden_window_live() {
        let (guard, title) = create_hidden_test_window("hidden");
        let raw = guard.hwnd.0 as isize;
        assert_eq!(find_main_window_hwnd(&title), raw);
        unsafe {
            let _ = ShowWindow(guard.hwnd, SW_HIDE);
            assert!(!IsWindowVisible(guard.hwnd).as_bool());
        }
        assert!(is_hwnd_hidden_or_iconic(raw));
        assert!(wake_main_window(raw, false));
        assert!(force_window_frame_refresh(raw));
        unsafe { assert!(IsWindowVisible(guard.hwnd).as_bool()); }
        assert!(!is_hwnd_hidden_or_iconic(raw));
        assert!(hide_main_window(raw));
        unsafe { assert!(!IsWindowVisible(guard.hwnd).as_bool()); }
    }

    #[test]
    fn win32_wake_restores_iconic_window_live() {
        let (guard, _title) = create_hidden_test_window("iconic");
        let raw = guard.hwnd.0 as isize;
        assert!(wake_main_window(raw, true));
        unsafe {
            let _ = ShowWindow(guard.hwnd, SW_MINIMIZE);
            assert!(IsIconic(guard.hwnd).as_bool());
        }
        assert!(is_hwnd_hidden_or_iconic(raw));
        assert!(wake_main_window(raw, true));
        unsafe {
            assert!(IsWindowVisible(guard.hwnd).as_bool());
            assert!(!IsIconic(guard.hwnd).as_bool());
        }
        assert!(!is_hwnd_hidden_or_iconic(raw));
    }

    #[test]
    fn win32_wake_rejects_null_and_destroyed_handles() {
        assert!(!wake_main_window(0, true) && !wake_main_window(0, false));
        assert!(!force_window_frame_refresh(0));
        assert!(!hide_main_window(0) && !invalidate_main_window(0));
        assert!(!is_hwnd_hidden_or_iconic(0));
        let raw = {
            let (guard, _title) = create_hidden_test_window("destroyed");
            guard.hwnd.0 as isize
        };
        assert!(!wake_main_window(raw, false) && !hide_main_window(raw));
        assert!(!force_window_frame_refresh(raw));
        assert!(!is_hwnd_hidden_or_iconic(raw));
    }

    #[test]
    fn win32_tray_spawn_tooltip_and_drop_completes_without_deadlock() {
        let state = build_ui_state();
        let (rgba, width, height) = build_tray_icon_rgba(&state.bundle.theme);
        let labels = TrayLabels::from_state(&state);
        let handle = Win32TrayHandle::spawn(
            rgba, width, height, labels, "Omen-RS Test".into(), None, Win32TrayWakeRefs::default(),
        )
        .expect("Win32 tray spawn should succeed");
        handle.set_tooltip("Omen-RS · CPU 52°C · GPU 49°C · BIOS Otomatik".into());
        let (done_tx, done_rx) = mpsc::channel();
        thread::spawn(move || {
            drop(handle);
            let _ = done_tx.send(());
        });
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("Win32TrayHandle::drop must finish within 3 seconds without deadlock");
    }
}

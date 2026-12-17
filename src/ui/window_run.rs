use std::cell::RefCell;
use std::sync::Arc;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, GetMessageW, SetWindowLongPtrW, TranslateMessage, GWLP_USERDATA, MSG,
};

use crate::model::error::UiError;
use crate::service::worker::StartupApplyConfig;
use crate::ui::autostart_state::init_autostart_service;
use crate::ui::color::Palette;
use crate::ui::items::Layout;
use crate::ui::renderer::Renderer;
use crate::ui::state::UiState;
use crate::ui::tray_recovery::{install_tray, register_taskbar_created, schedule_tray_retry};
use crate::ui::window::{FlyoutApp, ScreenshotJob};
use crate::ui::window_proc::{show, wnd_proc};
use crate::ui::window_win32::create_flyout_hwnd;
use crate::ui::worker::{HwndNotifier, WorkerHandle, WorkerSpawn};
use crate::ui::{should_show_at_startup, LaunchOptions};

const WINDOW_CLASS: &str = "OmenRsFlyoutWindow";

// Builds the hidden flyout, tray icon and worker, then runs the Win32 message loop until exit
pub fn run_flyout_loop(state: UiState, launch: LaunchOptions) -> Result<(), UiError> {
    register_taskbar_created();
    let title = state.text("app.title").to_string();
    let hwnd = create_flyout_hwnd(WINDOW_CLASS, &title, Some(wnd_proc))?;
    let app = match build_app(hwnd, state, &launch) {
        Ok(app) => app,
        Err(err) => {
            unsafe { let _ = DestroyWindow(hwnd); }
            return Err(err);
        }
    };
    let show_now = should_show_at_startup(launch.start_minimized, app.screenshot.is_some());
    let cell = Box::into_raw(Box::new(RefCell::new(app)));
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cell as isize) };
    if show_now {
        // SAFETY: `cell` stays alive until after the message loop below
        let app_cell = unsafe { &*cell };
        if let Ok(mut app) = app_cell.try_borrow_mut() {
            app.relayout();
            app.visible = true;
        }
        show(hwnd, app_cell);
    }
    run_message_loop();
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(cell));
    }
    Ok(())
}

fn build_app(hwnd: HWND, mut state: UiState, launch: &LaunchOptions) -> Result<FlyoutApp, UiError> {
    let renderer = Renderer::new(&state.bundle.theme.fonts)?;
    let screenshot_mode = launch.screenshot_path.is_some();
    let autostart = if screenshot_mode { None } else { init_autostart_service(&mut state) };
    let worker = WorkerHandle::spawn(worker_spawn(&state, screenshot_mode), state.bundle.app.shell.worker_join_timeout_ms, Arc::new(HwndNotifier::new(hwnd)));
    let theme_id = state.active_theme_id().to_string();
    let palette = Palette::from_theme(state.bundle.theme.palette_for(&theme_id));
    let screenshot = launch.screenshot_path.clone().map(|path| ScreenshotJob {
        path,
        snapshots_left: state.bundle.app.shell.screenshot_snapshots.max(1),
    });
    let mut app = FlyoutApp {
        hwnd, state, worker, autostart, renderer, tray: None, tray_retry_attempt: 0, palette,
        layout: Layout::default(), visible: false, hover: None, drag: None, tracking_leave: false,
        size_px: (1, 1), dpi: 96.0, last_hide: None, paint_failures: 0, screenshot, startup_trimmed: false,
    };
    app.relayout();
    if !screenshot_mode {
        app.tray = install_tray(&app);
        if app.tray.is_none() {
            schedule_tray_retry(&app);
        }
    }
    Ok(app)
}

// Screenshot runs never write hardware: safe mode on, startup auto-apply off
fn worker_spawn(state: &UiState, screenshot_mode: bool) -> WorkerSpawn {
    let mut startup_apply = StartupApplyConfig::from_user_settings(&state.bundle.user_settings);
    if screenshot_mode {
        startup_apply.enabled = false;
    }
    WorkerSpawn {
        config: state.bundle.app.clone(),
        safe_mode: state.is_safe_mode() || screenshot_mode,
        refresh_ms: state.bundle.user_settings.refresh_ms,
        startup_apply,
    }
}

fn run_message_loop() {
    let mut msg = MSG::default();
    // GetMessageW returns -1 on error; `> 0` keeps that from looping forever
    while unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) }.0 > 0 {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

//! System tray icon: keeps Voice Studio reachable while it runs in the background during games.

use crate::state::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

static TRAY_OK: AtomicBool = AtomicBool::new(false);

pub fn available<R: Runtime>(_app: &AppHandle<R>) -> bool {
    TRAY_OK.load(Ordering::Relaxed)
}

fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let ar = app
        .try_state::<AppState>()
        .map(|s| s.core.snapshot().settings.language == "ar")
        .unwrap_or(false);
    let (show, mute, quit) = if ar {
        ("إظهار Voice Studio", "كتم / إلغاء كتم الميكروفون", "خروج")
    } else {
        ("Show Voice Studio", "Mute / unmute microphone", "Quit")
    };
    let show_i = MenuItem::with_id(app, "show", show, true, None::<&str>)?;
    let mute_i = MenuItem::with_id(app, "mute", mute, true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_i, &mute_i, &sep, &quit_i])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Voice Studio")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "mute" => {
                if let Some(s) = app.try_state::<AppState>() {
                    s.core.toggle_mute();
                }
            }
            "quit" => {
                if let Some(s) = app.try_state::<AppState>() {
                    s.core.stop_engine();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    TRAY_OK.store(true, Ordering::Relaxed);
    Ok(())
}

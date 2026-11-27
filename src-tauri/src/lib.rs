//! Voice Studio desktop application (Tauri 2 backend).

// Tests favour readable step-by-step setup over struct-literal style.
#![cfg_attr(
    test,
    allow(clippy::field_reassign_with_default, clippy::needless_range_loop)
)]

mod background;
mod commands;
pub mod core;
mod hotkeys;
mod logger;
pub mod profiles;
mod state;
pub mod storage;
mod tray;

use crate::core::{Core, Emit};
use crate::state::AppState;
use crate::storage::Paths;
use std::sync::Arc;
use tauri::{Emitter, Manager, WindowEvent};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(hotkeys::handle)
                .build(),
        )
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let paths = Paths::new(config_dir, data_dir.clone())?;
            let log_path = logger::init(&data_dir);
            log::info!("Voice Studio {} starting", env!("CARGO_PKG_VERSION"));

            let handle = app.handle().clone();
            let emit: Emit = Arc::new(move |name, payload| {
                let _ = handle.emit(name, payload);
            });
            let core = Core::new(paths, emit);
            app.manage(AppState {
                core: core.clone(),
                hotkeys: Default::default(),
                log_path,
            });
            let errors = hotkeys::register_all(app.handle());
            if !errors.is_empty() {
                log::warn!("{} hotkey(s) could not be registered", errors.len());
            }
            core.preload_sounds();
            background::spawn_meters(core.clone());
            background::spawn_device_watcher(core.clone());
            if let Err(e) = tray::create(app.handle()) {
                log::warn!("tray icon unavailable: {e}");
            }

            let (auto, wizard) = {
                let d = core.snapshot();
                (d.settings.audio.auto_start, d.settings.wizard_completed)
            };
            if auto && wizard {
                let c = core.clone();
                std::thread::spawn(move || {
                    if let Err(e) = c.start_engine() {
                        log::warn!("auto-start failed: {e}");
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let to_tray = window
                    .app_handle()
                    .try_state::<AppState>()
                    .map(|s| s.core.snapshot().settings.audio.close_to_tray)
                    .unwrap_or(false);
                if to_tray && tray::available(window.app_handle()) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::list_audio_devices,
            commands::start_engine,
            commands::stop_engine,
            commands::engine_status,
            commands::engine_stats,
            commands::update_audio,
            commands::update_mic,
            commands::update_voice,
            commands::set_noise_mode,
            commands::set_voice_enabled,
            commands::set_muted,
            commands::set_language,
            commands::complete_wizard,
            commands::set_hotkeys,
            commands::refresh_hotkeys,
            commands::apply_preset,
            commands::save_user_preset,
            commands::update_user_preset,
            commands::delete_user_preset,
            commands::export_presets,
            commands::import_presets,
            commands::import_sounds,
            commands::update_sound,
            commands::delete_sound,
            commands::play_sound,
            commands::stop_sound,
            commands::stop_all_sounds,
            commands::preview_sound,
            commands::stop_preview,
            commands::add_category,
            commands::rename_category,
            commands::delete_category,
            commands::save_soundboard_profile,
            commands::load_soundboard_profile,
            commands::delete_soundboard_profile,
            commands::start_test_recording,
            commands::play_test_recording,
            commands::save_test_recording,
            commands::save_profile,
            commands::apply_profile,
            commands::update_profile,
            commands::delete_profile,
            commands::export_profile,
            commands::import_profile,
            commands::export_all,
            commands::import_all,
            commands::diagnostics,
            commands::log_path,
            commands::open_url,
            commands::open_folder,
            commands::open_sound_settings,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Voice Studio")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<AppState>() {
                    state.core.stop_engine();
                }
                log::info!("Voice Studio exiting");
            }
        });
}

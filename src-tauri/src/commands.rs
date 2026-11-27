//! Tauri commands: the safe, typed bridge between the React UI and the native core.
//!
//! Commands are `async` so they run on Tauri's worker pool rather than the UI thread.

use crate::core::{ApiError, ApiResult, Bootstrap, Diagnostics, ImportResult, StatsSnapshot};
use crate::hotkeys::{self, HotkeyError};
use crate::state::AppState;
use crate::storage::*;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use vs_engine::vs_dsp::{MicSettings, NoiseMode, VoiceSettings};
use vs_engine::{list_devices, DeviceList, EngineStatus};

type S<'a> = State<'a, AppState>;

#[tauri::command]
pub async fn bootstrap(state: S<'_>) -> ApiResult<Bootstrap> {
    Ok(state.core.bootstrap())
}

#[tauri::command]
pub async fn list_audio_devices() -> ApiResult<DeviceList> {
    Ok(list_devices())
}

// ---------------------------------------------------------------- engine

#[tauri::command]
pub async fn start_engine(state: S<'_>) -> ApiResult<EngineStatus> {
    state.core.start_engine()
}

#[tauri::command]
pub async fn stop_engine(state: S<'_>) -> ApiResult<EngineStatus> {
    Ok(state.core.stop_engine())
}

#[tauri::command]
pub async fn engine_status(state: S<'_>) -> ApiResult<EngineStatus> {
    Ok(state.core.status())
}

#[tauri::command]
pub async fn engine_stats(state: S<'_>) -> ApiResult<StatsSnapshot> {
    Ok(state.core.stats_snapshot())
}

// ---------------------------------------------------------------- settings

#[tauri::command]
pub async fn update_audio(state: S<'_>, prefs: AudioPrefs) -> ApiResult<EngineStatus> {
    state.core.update_audio(prefs)
}

#[tauri::command]
pub async fn update_mic(state: S<'_>, mic: MicSettings) -> ApiResult<()> {
    state.core.update_mic(mic);
    Ok(())
}

#[tauri::command]
pub async fn update_voice(state: S<'_>, voice: VoiceState) -> ApiResult<()> {
    state.core.update_voice(voice);
    Ok(())
}

#[tauri::command]
pub async fn set_noise_mode(state: S<'_>, mode: NoiseMode) -> ApiResult<AppSettings> {
    Ok(state.core.set_noise_mode(mode))
}

#[tauri::command]
pub async fn set_voice_enabled(state: S<'_>, enabled: bool) -> ApiResult<AppSettings> {
    Ok(state.core.set_voice_enabled(enabled))
}

#[tauri::command]
pub async fn set_muted(state: S<'_>, muted: bool) -> ApiResult<AppSettings> {
    Ok(state.core.set_muted(muted))
}

#[tauri::command]
pub async fn set_language(state: S<'_>, language: String) -> ApiResult<AppSettings> {
    Ok(state.core.set_language(&language))
}

#[tauri::command]
pub async fn complete_wizard(state: S<'_>) -> ApiResult<AppSettings> {
    Ok(state.core.complete_wizard())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyUpdate {
    settings: AppSettings,
    errors: Vec<HotkeyError>,
}

#[tauri::command]
pub async fn set_hotkeys(
    app: AppHandle,
    state: S<'_>,
    hotkeys: HotkeySettings,
) -> ApiResult<HotkeyUpdate> {
    let settings = state.core.set_hotkeys(hotkeys);
    let errors = hotkeys::register_all(&app);
    Ok(HotkeyUpdate { settings, errors })
}

#[tauri::command]
pub async fn refresh_hotkeys(app: AppHandle) -> ApiResult<Vec<HotkeyError>> {
    Ok(hotkeys::register_all(&app))
}

// ---------------------------------------------------------------- presets

#[tauri::command]
pub async fn apply_preset(state: S<'_>, id: String) -> ApiResult<VoiceState> {
    state.core.apply_preset(&id)
}

#[tauri::command]
pub async fn save_user_preset(
    state: S<'_>,
    name: String,
    icon: String,
    based_on: Option<String>,
    voice: VoiceSettings,
) -> ApiResult<UserPreset> {
    state.core.save_user_preset(name, icon, based_on, voice)
}

#[tauri::command]
pub async fn update_user_preset(state: S<'_>, preset: UserPreset) -> ApiResult<UserPreset> {
    state.core.update_user_preset(preset)
}

#[tauri::command]
pub async fn delete_user_preset(app: AppHandle, state: S<'_>, id: String) -> ApiResult<()> {
    state.core.delete_user_preset(&id)?;
    hotkeys::register_all(&app);
    Ok(())
}

#[tauri::command]
pub async fn export_presets(
    state: S<'_>,
    path: PathBuf,
    ids: Option<Vec<String>>,
) -> ApiResult<usize> {
    state.core.export_presets(&path, ids)
}

#[tauri::command]
pub async fn import_presets(state: S<'_>, path: PathBuf) -> ApiResult<Vec<UserPreset>> {
    state.core.import_presets(&path)
}

// ---------------------------------------------------------------- soundboard

#[tauri::command]
pub async fn import_sounds(
    app: AppHandle,
    state: S<'_>,
    paths: Vec<PathBuf>,
    category: Option<String>,
) -> ApiResult<ImportResult> {
    let r = state.core.import_sounds(paths, category);
    hotkeys::register_all(&app);
    Ok(r)
}

#[tauri::command]
pub async fn update_sound(
    app: AppHandle,
    state: S<'_>,
    sound: SoundEntry,
) -> ApiResult<SoundEntry> {
    let s = state.core.update_sound(sound)?;
    hotkeys::register_all(&app);
    Ok(s)
}

#[tauri::command]
pub async fn delete_sound(app: AppHandle, state: S<'_>, id: String) -> ApiResult<()> {
    state.core.delete_sound(&id)?;
    hotkeys::register_all(&app);
    Ok(())
}

#[tauri::command]
pub async fn play_sound(state: S<'_>, id: String) -> ApiResult<()> {
    state.core.play_sound(&id)
}

#[tauri::command]
pub async fn stop_sound(state: S<'_>, id: String) -> ApiResult<()> {
    state.core.stop_sound(&id);
    Ok(())
}

#[tauri::command]
pub async fn stop_all_sounds(state: S<'_>) -> ApiResult<()> {
    state.core.stop_all_sounds();
    Ok(())
}

#[tauri::command]
pub async fn preview_sound(state: S<'_>, id: String) -> ApiResult<()> {
    state.core.preview_sound(&id)
}

#[tauri::command]
pub async fn stop_preview(state: S<'_>) -> ApiResult<()> {
    state.core.engine.stop_preview();
    Ok(())
}

#[tauri::command]
pub async fn add_category(state: S<'_>, name: String) -> ApiResult<Category> {
    state.core.add_category(name)
}

#[tauri::command]
pub async fn rename_category(state: S<'_>, id: String, name: String) -> ApiResult<()> {
    state.core.rename_category(&id, name)
}

#[tauri::command]
pub async fn delete_category(state: S<'_>, id: String) -> ApiResult<()> {
    state.core.delete_category(&id)
}

#[tauri::command]
pub async fn save_soundboard_profile(state: S<'_>, name: String) -> ApiResult<SoundboardProfile> {
    state.core.save_soundboard_profile(name)
}

#[tauri::command]
pub async fn load_soundboard_profile(
    app: AppHandle,
    state: S<'_>,
    id: String,
) -> ApiResult<SoundboardData> {
    let d = state.core.load_soundboard_profile(&id)?;
    hotkeys::register_all(&app);
    Ok(d)
}

#[tauri::command]
pub async fn delete_soundboard_profile(state: S<'_>, id: String) -> ApiResult<()> {
    state.core.delete_soundboard_profile(&id)
}

// ---------------------------------------------------------------- mic test

#[tauri::command]
pub async fn start_test_recording(state: S<'_>, seconds: f32) -> ApiResult<()> {
    state.core.start_test_recording(seconds)
}

#[tauri::command]
pub async fn play_test_recording(state: S<'_>, which: String) -> ApiResult<()> {
    state.core.play_test_recording(&which)
}

#[tauri::command]
pub async fn save_test_recording(state: S<'_>, which: String, path: PathBuf) -> ApiResult<()> {
    state.core.save_test_recording(&which, &path)
}

// ---------------------------------------------------------------- profiles

#[tauri::command]
pub async fn save_profile(state: S<'_>, name: String, icon: String) -> ApiResult<GameProfile> {
    state.core.save_profile(name, icon)
}

#[tauri::command]
pub async fn apply_profile(app: AppHandle, state: S<'_>, id: String) -> ApiResult<AppSettings> {
    let s = state.core.apply_profile(&id)?;
    hotkeys::register_all(&app);
    Ok(s)
}

#[tauri::command]
pub async fn update_profile(state: S<'_>, profile: GameProfile) -> ApiResult<GameProfile> {
    state.core.update_profile(profile)
}

#[tauri::command]
pub async fn delete_profile(state: S<'_>, id: String) -> ApiResult<()> {
    state.core.delete_profile(&id)
}

#[tauri::command]
pub async fn export_profile(state: S<'_>, id: String, path: PathBuf) -> ApiResult<()> {
    state.core.export_profile(&id, &path)
}

#[tauri::command]
pub async fn import_profile(state: S<'_>, path: PathBuf) -> ApiResult<GameProfile> {
    state.core.import_profile(&path)
}

#[tauri::command]
pub async fn export_all(state: S<'_>, path: PathBuf) -> ApiResult<()> {
    state.core.export_all(&path)
}

#[tauri::command]
pub async fn import_all(app: AppHandle, state: S<'_>, path: PathBuf) -> ApiResult<AppSettings> {
    let s = state.core.import_all(&path)?;
    hotkeys::register_all(&app);
    Ok(s)
}

// ---------------------------------------------------------------- diagnostics & misc

#[tauri::command]
pub async fn diagnostics(state: S<'_>) -> ApiResult<Diagnostics> {
    Ok(state.core.diagnostics())
}

#[tauri::command]
pub async fn log_path(state: S<'_>) -> ApiResult<String> {
    Ok(state.log_path.display().to_string())
}

const ALLOWED_URLS: &[&str] = &[
    "https://vb-audio.com/",
    "https://support.discord.com/",
    "https://obsproject.com/",
];

/// Open an external web page in the default browser (allow-listed destinations only).
#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> ApiResult<()> {
    if !ALLOWED_URLS.iter().any(|p| url.starts_with(p)) {
        return Err(ApiError::new("forbidden", "URL not allowed"));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| ApiError::new("opener", e.to_string()))
}

/// Open one of the app's own folders (data, config, logs) in the file explorer.
#[tauri::command]
pub async fn open_folder(app: AppHandle, state: S<'_>, which: String) -> ApiResult<()> {
    let p = &state.core.paths;
    let path = match which.as_str() {
        "config" => p.config_dir.clone(),
        "sounds" => p.sounds_dir.clone(),
        _ => p.data_dir.clone(),
    };
    app.opener()
        .open_path(path.display().to_string(), None::<&str>)
        .map_err(|e| ApiError::new("opener", e.to_string()))
}

/// Windows sound settings (to set default devices or check privacy permissions).
#[tauri::command]
pub async fn open_sound_settings(app: AppHandle, which: String) -> ApiResult<()> {
    let target = match which.as_str() {
        "privacy" => "ms-settings:privacy-microphone",
        "classic" => "mmsys.cpl",
        _ => "ms-settings:sound",
    };
    if cfg!(target_os = "windows") {
        if target.ends_with(".cpl") {
            std::process::Command::new("control")
                .arg(target)
                .spawn()
                .map_err(|e| ApiError::new("io", e.to_string()))?;
            return Ok(());
        }
        app.opener()
            .open_url(target, None::<&str>)
            .map_err(|e| ApiError::new("opener", e.to_string()))
    } else {
        Err(ApiError::new("unsupported", "only available on Windows"))
    }
}

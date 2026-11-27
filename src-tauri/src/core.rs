//! Application core: owns the audio engine and all persisted data, and implements every operation
//! the UI and global hotkeys can trigger. It does not depend on Tauri (events go through an
//! injected `Emit` callback) so it can be unit tested.
//!
//! Locking rule: the `data` mutex is never held while calling a blocking engine operation
//! (start/stop/record/preview), because the engine's control thread may call back into the core.

use crate::profiles::builtin_profiles;
use crate::storage::*;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use vs_engine::routing::{self, RoutingIssue, RoutingPlan};
use vs_engine::vs_dsp::presets::{builtin, builtin_presets, BuiltinPreset};
use vs_engine::vs_dsp::{DspParams, MicSettings, NoiseMode};
use vs_engine::{
    decode_file, list_devices, AudioEngine, DeviceList, EngineConfig, EngineError, EngineEvent,
    EngineState, EngineStatus, SoundData,
};

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

impl ApiError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl From<EngineError> for ApiError {
    fn from(e: EngineError) -> Self {
        Self::new(e.code(), e.to_string())
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        Self::new("io", e.to_string())
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// Everything persisted.
#[derive(Debug, Clone, Default)]
pub struct Data {
    pub settings: AppSettings,
    pub presets: Vec<UserPreset>,
    pub soundboard: SoundboardData,
    pub profiles: Vec<GameProfile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: AppSettings,
    pub builtin_presets: Vec<BuiltinPreset>,
    pub user_presets: Vec<UserPreset>,
    pub soundboard: SoundboardData,
    pub profiles: Vec<GameProfile>,
    pub builtin_profiles: Vec<GameProfile>,
    pub devices: DeviceList,
    pub status: EngineStatus,
    pub app: AppInfo,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub config_dir: String,
    pub data_dir: String,
    pub os: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported: Vec<SoundEntry>,
    pub errors: Vec<ApiError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSnapshot {
    pub dsp_load: f32,
    pub dsp_load_peak: f32,
    pub dsp_latency_ms: f32,
    pub total_latency_ms: f32,
    pub input_callbacks: u64,
    pub virtual_underruns: u64,
    pub monitor_underruns: u64,
    pub virtual_overruns: u64,
    pub monitor_overruns: u64,
    pub virtual_fill_ms: f32,
    pub monitor_fill_ms: f32,
    pub virtual_target_ms: f32,
    pub monitor_target_ms: f32,
    pub virtual_drift_ppm: f32,
    pub monitor_drift_ppm: f32,
    pub stream_errors: u32,
    pub feedback_trips: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub app: AppInfo,
    pub devices: DeviceList,
    pub status: EngineStatus,
    pub stats: StatsSnapshot,
    pub issues: Vec<RoutingIssue>,
    pub hotkey_errors: Vec<String>,
    pub sound_count: usize,
    pub preset_count: usize,
    pub profile_count: usize,
}

/// Stable 64-bit key for a sound id (FNV-1a), used to identify clips on the audio thread.
pub fn sound_key(id: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h.max(1)
}

pub struct Core {
    pub engine: AudioEngine,
    pub paths: Paths,
    data: Mutex<Data>,
    sounds: Mutex<HashMap<String, Arc<SoundData>>>,
    keys: Mutex<HashMap<u64, String>>,
    pub hotkey_errors: Mutex<Vec<String>>,
    emit: Emit,
}

impl Core {
    pub fn new(paths: Paths, emit: Emit) -> Arc<Self> {
        let data = Data {
            settings: load_json(&paths.settings()),
            presets: load_json::<PresetFile>(&paths.presets()).presets,
            soundboard: load_json(&paths.soundboard()),
            profiles: load_json::<ProfileFile>(&paths.profiles()).profiles,
        };
        let core = Arc::new_cyclic(|weak: &Weak<Core>| {
            let w = weak.clone();
            let emit_ev = emit.clone();
            let engine = AudioEngine::new(move |ev| on_engine_event(&w, &emit_ev, ev));
            Core {
                engine,
                paths,
                data: Mutex::new(data),
                sounds: Mutex::new(HashMap::new()),
                keys: Mutex::new(HashMap::new()),
                hotkey_errors: Mutex::new(Vec::new()),
                emit,
            }
        });
        {
            let d = core.lock();
            core.apply_controls(&d);
            core.engine.set_params(dsp_params(&d));
            let mut keys = core.keys.lock().unwrap();
            for s in &d.soundboard.sounds {
                keys.insert(sound_key(&s.id), s.id.clone());
            }
        }
        core
    }

    pub fn lock(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn emit(&self, event: &str, payload: Value) {
        (self.emit)(event, payload)
    }

    pub fn snapshot(&self) -> Data {
        self.lock().clone()
    }

    // ------------------------------------------------------------------
    // Persistence helpers
    // ------------------------------------------------------------------

    fn save_settings(&self, d: &Data) {
        if let Err(e) = save_json(&self.paths.settings(), &d.settings) {
            log::error!("saving settings failed: {e}");
        }
    }

    fn save_presets(&self, d: &Data) -> ApiResult<()> {
        save_json(
            &self.paths.presets(),
            &PresetFile {
                presets: d.presets.clone(),
            },
        )?;
        Ok(())
    }

    fn save_soundboard(&self, d: &Data) -> ApiResult<()> {
        save_json(&self.paths.soundboard(), &d.soundboard)?;
        Ok(())
    }

    fn save_profiles(&self, d: &Data) -> ApiResult<()> {
        save_json(
            &self.paths.profiles(),
            &ProfileFile {
                profiles: d.profiles.clone(),
            },
        )?;
        Ok(())
    }

    /// Notify the UI that settings changed outside of its own request (hotkeys, engine events).
    fn notify_settings(&self, d: &Data) {
        self.emit("settings-changed", json!(d.settings));
    }

    // ------------------------------------------------------------------
    // Engine bridging
    // ------------------------------------------------------------------

    fn apply_controls(&self, d: &Data) {
        let a = &d.settings.audio;
        let c = self.engine.controls();
        c.input_gain_db.store(a.input_gain_db);
        c.mic_volume.store(a.mic_volume);
        c.output_volume.store(a.output_volume);
        c.monitor_volume.store(a.monitor_volume);
        c.soundboard_volume.store(a.soundboard_volume);
        c.monitor_enabled
            .store(a.monitor_enabled, Ordering::Relaxed);
        c.hear_soundboard
            .store(a.hear_soundboard, Ordering::Relaxed);
        c.input_channel
            .store(a.input_channel.to_u8(), Ordering::Relaxed);
        c.feedback_protection
            .store(a.feedback_protection, Ordering::Relaxed);
        c.muted.store(d.settings.muted, Ordering::Relaxed);
        c.ptt_enabled
            .store(d.settings.hotkeys.push_to_talk_enabled, Ordering::Relaxed);
    }

    fn engine_config(d: &Data) -> EngineConfig {
        let a = &d.settings.audio;
        EngineConfig {
            input: a.input.clone(),
            virtual_output: a.virtual_output.clone(),
            monitor_output: a.monitor_output.clone(),
            monitor_stream: true,
            profile: a.profile,
        }
    }

    pub fn status(&self) -> EngineStatus {
        self.engine.status()
    }

    pub fn start_engine(&self) -> ApiResult<EngineStatus> {
        let cfg = {
            let d = self.lock();
            self.apply_controls(&d);
            self.engine.set_params(dsp_params(&d));
            Self::engine_config(&d)
        };
        Ok(self.engine.start(cfg)?)
    }

    pub fn stop_engine(&self) -> EngineStatus {
        self.engine.stop()
    }

    pub fn bootstrap(&self) -> Bootstrap {
        let d = self.snapshot();
        Bootstrap {
            settings: d.settings,
            builtin_presets: builtin_presets(),
            user_presets: d.presets,
            soundboard: d.soundboard,
            profiles: d.profiles,
            builtin_profiles: builtin_profiles(),
            devices: list_devices(),
            status: self.status(),
            app: self.app_info(),
        }
    }

    pub fn app_info(&self) -> AppInfo {
        AppInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            config_dir: self.paths.config_dir.display().to_string(),
            data_dir: self.paths.data_dir.display().to_string(),
            os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        }
    }

    // ------------------------------------------------------------------
    // Settings
    // ------------------------------------------------------------------

    /// Update audio preferences. Volume changes apply instantly; device/profile changes restart a
    /// running engine.
    pub fn update_audio(&self, prefs: AudioPrefs) -> ApiResult<EngineStatus> {
        let (restart, cfg) = {
            let mut d = self.lock();
            let old = d.settings.audio.clone();
            let restart = old.input != prefs.input
                || old.virtual_output != prefs.virtual_output
                || old.monitor_output != prefs.monitor_output
                || old.profile != prefs.profile;
            d.settings.audio = prefs;
            self.apply_controls(&d);
            self.save_settings(&d);
            (restart, Self::engine_config(&d))
        };
        let state = self.engine.status().state;
        if restart && matches!(state, EngineState::Running | EngineState::Recovering) {
            return Ok(self.engine.start(cfg)?);
        }
        Ok(self.engine.status())
    }

    pub fn update_mic(&self, mic: MicSettings) {
        let mut d = self.lock();
        if mic.noise.mode != NoiseMode::Off {
            d.settings.last_noise_mode = mic.noise.mode;
        }
        d.settings.mic = mic;
        self.engine.set_params(dsp_params(&d));
        self.save_settings(&d);
    }

    pub fn update_voice(&self, voice: VoiceState) {
        let mut d = self.lock();
        d.settings.voice = voice;
        self.engine.set_params(dsp_params(&d));
        self.save_settings(&d);
    }

    pub fn set_noise_mode(&self, mode: NoiseMode) -> AppSettings {
        let mut d = self.lock();
        d.settings.mic.noise.mode = mode;
        if mode != NoiseMode::Off {
            d.settings.last_noise_mode = mode;
        }
        self.engine.set_params(dsp_params(&d));
        self.save_settings(&d);
        d.settings.clone()
    }

    pub fn set_voice_enabled(&self, enabled: bool) -> AppSettings {
        let mut d = self.lock();
        d.settings.voice.enabled = enabled;
        self.engine.set_params(dsp_params(&d));
        self.save_settings(&d);
        d.settings.clone()
    }

    pub fn set_muted(&self, muted: bool) -> AppSettings {
        let mut d = self.lock();
        d.settings.muted = muted;
        self.engine.controls().muted.store(muted, Ordering::Relaxed);
        self.save_settings(&d);
        d.settings.clone()
    }

    pub fn set_language(&self, lang: &str) -> AppSettings {
        let mut d = self.lock();
        d.settings.language = if lang == "en" { "en" } else { "ar" }.into();
        self.save_settings(&d);
        d.settings.clone()
    }

    pub fn set_hotkeys(&self, hotkeys: HotkeySettings) -> AppSettings {
        let mut d = self.lock();
        d.settings.hotkeys = hotkeys;
        self.apply_controls(&d);
        self.save_settings(&d);
        d.settings.clone()
    }

    pub fn complete_wizard(&self) -> AppSettings {
        let mut d = self.lock();
        d.settings.wizard_completed = true;
        self.save_settings(&d);
        d.settings.clone()
    }

    // ------------------------------------------------------------------
    // Hotkey actions (also used by the tray)
    // ------------------------------------------------------------------

    pub fn toggle_mute(&self) -> bool {
        let muted = !self.lock().settings.muted;
        let s = self.set_muted(muted);
        self.notify_settings(&Data {
            settings: s,
            ..Default::default()
        });
        muted
    }

    pub fn toggle_noise(&self) -> NoiseMode {
        let (cur, last) = {
            let d = self.lock();
            (d.settings.mic.noise.mode, d.settings.last_noise_mode)
        };
        let next = if cur == NoiseMode::Off {
            if last == NoiseMode::Off {
                NoiseMode::Medium
            } else {
                last
            }
        } else {
            NoiseMode::Off
        };
        let s = self.set_noise_mode(next);
        self.emit("settings-changed", json!(s));
        next
    }

    pub fn toggle_voice(&self) -> bool {
        let enabled = !self.lock().settings.voice.enabled;
        let s = self.set_voice_enabled(enabled);
        self.emit("settings-changed", json!(s));
        enabled
    }

    pub fn set_ptt_pressed(&self, pressed: bool) {
        self.engine
            .controls()
            .ptt_pressed
            .store(pressed, Ordering::Relaxed);
        self.emit("ptt", json!({ "pressed": pressed }));
    }

    /// All preset ids in display order (built-ins first, then user presets).
    fn preset_ids(d: &Data) -> Vec<String> {
        builtin_presets()
            .iter()
            .map(|p| format!("builtin:{}", p.id))
            .chain(d.presets.iter().map(|p| format!("user:{}", p.id)))
            .collect()
    }

    pub fn cycle_preset(&self, dir: i32) -> ApiResult<VoiceState> {
        let next = {
            let d = self.lock();
            let ids = Self::preset_ids(&d);
            let cur = ids
                .iter()
                .position(|i| *i == d.settings.voice.active_preset)
                .unwrap_or(0) as i32;
            let n = ids.len() as i32;
            ids[((cur + dir).rem_euclid(n)) as usize].clone()
        };
        let v = self.apply_preset(&next)?;
        let s = self.lock().settings.clone();
        self.emit("settings-changed", json!(s));
        Ok(v)
    }

    // ------------------------------------------------------------------
    // Presets
    // ------------------------------------------------------------------

    pub fn apply_preset(&self, id: &str) -> ApiResult<VoiceState> {
        let mut d = self.lock();
        let settings = if let Some(b) = id.strip_prefix("builtin:") {
            builtin(b)
                .map(|p| p.voice)
                .ok_or_else(|| ApiError::new("not_found", format!("unknown preset {id}")))?
        } else if let Some(u) = id.strip_prefix("user:") {
            d.presets
                .iter()
                .find(|p| p.id == u)
                .map(|p| p.voice)
                .ok_or_else(|| ApiError::new("not_found", format!("unknown preset {id}")))?
        } else {
            return Err(ApiError::new("not_found", format!("unknown preset {id}")));
        };
        d.settings.voice.active_preset = id.into();
        d.settings.voice.settings = settings;
        d.settings.voice.enabled = true;
        self.engine.set_params(dsp_params(&d));
        self.save_settings(&d);
        Ok(d.settings.voice.clone())
    }

    pub fn save_user_preset(
        &self,
        name: String,
        icon: String,
        based_on: Option<String>,
        voice: vs_engine::vs_dsp::VoiceSettings,
    ) -> ApiResult<UserPreset> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(ApiError::new("invalid", "preset name is empty"));
        }
        let mut d = self.lock();
        let p = UserPreset {
            name,
            icon,
            based_on,
            voice,
            ..Default::default()
        };
        d.presets.push(p.clone());
        d.settings.voice.active_preset = format!("user:{}", p.id);
        d.settings.voice.settings = voice;
        self.engine.set_params(dsp_params(&d));
        self.save_presets(&d)?;
        self.save_settings(&d);
        Ok(p)
    }

    pub fn update_user_preset(&self, preset: UserPreset) -> ApiResult<UserPreset> {
        let mut d = self.lock();
        let Some(slot) = d.presets.iter_mut().find(|p| p.id == preset.id) else {
            return Err(ApiError::new("not_found", "preset not found"));
        };
        *slot = preset.clone();
        if d.settings.voice.active_preset == format!("user:{}", preset.id) {
            d.settings.voice.settings = preset.voice;
            self.engine.set_params(dsp_params(&d));
            self.save_settings(&d);
        }
        self.save_presets(&d)?;
        Ok(preset)
    }

    pub fn delete_user_preset(&self, id: &str) -> ApiResult<()> {
        let mut d = self.lock();
        d.presets.retain(|p| p.id != id);
        let key = format!("user:{id}");
        d.settings.hotkeys.presets.remove(&key);
        if d.settings.voice.active_preset == key {
            d.settings.voice = VoiceState::default();
            self.engine.set_params(dsp_params(&d));
        }
        self.save_presets(&d)?;
        self.save_settings(&d);
        Ok(())
    }

    pub fn export_presets(&self, path: &Path, ids: Option<Vec<String>>) -> ApiResult<usize> {
        let d = self.lock();
        let list: Vec<UserPreset> = d
            .presets
            .iter()
            .filter(|p| ids.as_ref().is_none_or(|ids| ids.contains(&p.id)))
            .cloned()
            .collect();
        write_export(path, FORMAT_PRESETS, &list)?;
        Ok(list.len())
    }

    pub fn import_presets(&self, path: &Path) -> ApiResult<Vec<UserPreset>> {
        let list: Vec<UserPreset> =
            read_export(path, FORMAT_PRESETS).map_err(|e| ApiError::new("invalid_file", e))?;
        let mut d = self.lock();
        let mut added = Vec::new();
        for mut p in list {
            // Always re-key imported presets so they never collide with existing ones.
            p.id = new_id("p_");
            p.created_at = now_ms();
            d.presets.push(p.clone());
            added.push(p);
        }
        self.save_presets(&d)?;
        Ok(added)
    }

    // ------------------------------------------------------------------
    // Soundboard
    // ------------------------------------------------------------------

    fn clip(&self, entry: &SoundEntry) -> ApiResult<Arc<SoundData>> {
        if let Some(c) = self.sounds.lock().unwrap().get(&entry.id) {
            return Ok(c.clone());
        }
        let path = self.paths.sounds_dir.join(&entry.file);
        let data = Arc::new(
            decode_file(&path)
                .map_err(|e| ApiError::new("decode", format!("{}: {e}", entry.name)))?,
        );
        self.sounds
            .lock()
            .unwrap()
            .insert(entry.id.clone(), data.clone());
        Ok(data)
    }

    /// Decode every sound in the background so the first press plays instantly.
    pub fn preload_sounds(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::spawn(move || {
            let sounds = me.lock().soundboard.sounds.clone();
            for s in sounds {
                if let Err(e) = me.clip(&s) {
                    log::warn!("could not preload sound {}: {}", s.name, e.message);
                }
            }
        });
    }

    pub fn import_sounds(&self, paths: Vec<PathBuf>, category: Option<String>) -> ImportResult {
        let mut imported = Vec::new();
        let mut errors = Vec::new();
        for src in paths {
            let name = src
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "sound".into());
            let data = match decode_file(&src) {
                Ok(d) => Arc::new(d),
                Err(e) => {
                    errors.push(ApiError::new("decode", format!("{name}: {e}")));
                    continue;
                }
            };
            let mut entry = SoundEntry {
                name: name.clone(),
                category: category.clone(),
                duration: data.duration_secs(),
                ..Default::default()
            };
            let ext = src
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_else(|| "bin".into());
            entry.file = format!("{}.{}", entry.id, ext);
            if let Err(e) = std::fs::copy(&src, self.paths.sounds_dir.join(&entry.file)) {
                errors.push(ApiError::new("io", format!("{name}: {e}")));
                continue;
            }
            self.sounds.lock().unwrap().insert(entry.id.clone(), data);
            self.keys
                .lock()
                .unwrap()
                .insert(sound_key(&entry.id), entry.id.clone());
            imported.push(entry);
        }
        if !imported.is_empty() {
            let mut d = self.lock();
            d.soundboard.sounds.extend(imported.iter().cloned());
            if let Err(e) = self.save_soundboard(&d) {
                errors.push(e);
            }
        }
        ImportResult { imported, errors }
    }

    pub fn update_sound(&self, entry: SoundEntry) -> ApiResult<SoundEntry> {
        let mut d = self.lock();
        let Some(slot) = d.soundboard.sounds.iter_mut().find(|s| s.id == entry.id) else {
            return Err(ApiError::new("not_found", "sound not found"));
        };
        // The file and duration are owned by the backend.
        let file = slot.file.clone();
        let duration = slot.duration;
        *slot = SoundEntry {
            file,
            duration,
            volume: entry.volume.clamp(0.0, 2.0),
            ..entry
        };
        let updated = slot.clone();
        self.save_soundboard(&d)?;
        Ok(updated)
    }

    pub fn delete_sound(&self, id: &str) -> ApiResult<()> {
        self.engine.stop_sound(sound_key(id));
        let mut d = self.lock();
        let file = d
            .soundboard
            .sounds
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.file.clone());
        d.soundboard.sounds.retain(|s| s.id != id);
        // Only delete the file if no saved soundboard profile still references it.
        let referenced = d
            .soundboard
            .profiles
            .iter()
            .any(|p| p.sounds.iter().any(|s| Some(&s.file) == file.as_ref()));
        if let (Some(f), false) = (file, referenced) {
            let _ = std::fs::remove_file(self.paths.sounds_dir.join(f));
        }
        self.sounds.lock().unwrap().remove(id);
        self.save_soundboard(&d)
    }

    fn find_sound(&self, id: &str) -> ApiResult<SoundEntry> {
        self.lock()
            .soundboard
            .sounds
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| ApiError::new("not_found", "sound not found"))
    }

    pub fn play_sound(&self, id: &str) -> ApiResult<()> {
        if self.engine.status().state != EngineState::Running {
            return Err(ApiError::new(
                "not_running",
                "Start processing to play sounds into the virtual microphone.",
            ));
        }
        let entry = self.find_sound(id)?;
        let data = self.clip(&entry)?;
        self.engine
            .play_sound(sound_key(id), data, entry.volume, true);
        Ok(())
    }

    pub fn stop_sound(&self, id: &str) {
        self.engine.stop_sound(sound_key(id));
    }

    pub fn stop_all_sounds(&self) {
        self.engine.stop_all_sounds();
        self.engine.stop_preview();
    }

    pub fn preview_sound(&self, id: &str) -> ApiResult<()> {
        let entry = self.find_sound(id)?;
        let data = self.clip(&entry)?;
        let (device, vol) = {
            let d = self.lock();
            (
                d.settings.audio.monitor_output.clone(),
                d.settings.audio.monitor_volume,
            )
        };
        Ok(self.engine.preview(data, entry.volume * vol, device)?)
    }

    pub fn sound_id_for_key(&self, key: u64) -> Option<String> {
        self.keys.lock().unwrap().get(&key).cloned()
    }

    pub fn add_category(&self, name: String) -> ApiResult<Category> {
        let mut d = self.lock();
        let c = Category {
            id: new_id("c_"),
            name: name.trim().to_string(),
        };
        d.soundboard.categories.push(c.clone());
        self.save_soundboard(&d)?;
        Ok(c)
    }

    pub fn rename_category(&self, id: &str, name: String) -> ApiResult<()> {
        let mut d = self.lock();
        if let Some(c) = d.soundboard.categories.iter_mut().find(|c| c.id == id) {
            c.name = name.trim().to_string();
        }
        self.save_soundboard(&d)
    }

    pub fn delete_category(&self, id: &str) -> ApiResult<()> {
        let mut d = self.lock();
        d.soundboard.categories.retain(|c| c.id != id);
        for s in d.soundboard.sounds.iter_mut() {
            if s.category.as_deref() == Some(id) {
                s.category = None;
            }
        }
        self.save_soundboard(&d)
    }

    pub fn save_soundboard_profile(&self, name: String) -> ApiResult<SoundboardProfile> {
        let mut d = self.lock();
        let p = SoundboardProfile {
            id: new_id("sp_"),
            name: name.trim().to_string(),
            categories: d.soundboard.categories.clone(),
            sounds: d.soundboard.sounds.clone(),
            created_at: now_ms(),
        };
        d.soundboard.profiles.push(p.clone());
        self.save_soundboard(&d)?;
        Ok(p)
    }

    pub fn load_soundboard_profile(&self, id: &str) -> ApiResult<SoundboardData> {
        self.engine.stop_all_sounds();
        let mut d = self.lock();
        let p = d
            .soundboard
            .profiles
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| ApiError::new("not_found", "soundboard profile not found"))?;
        // Drop entries whose audio file no longer exists.
        let sounds: Vec<SoundEntry> = p
            .sounds
            .into_iter()
            .filter(|s| self.paths.sounds_dir.join(&s.file).exists())
            .collect();
        {
            let mut keys = self.keys.lock().unwrap();
            for s in &sounds {
                keys.insert(sound_key(&s.id), s.id.clone());
            }
        }
        d.soundboard.categories = p.categories;
        d.soundboard.sounds = sounds;
        self.save_soundboard(&d)?;
        Ok(d.soundboard.clone())
    }

    pub fn delete_soundboard_profile(&self, id: &str) -> ApiResult<()> {
        let mut d = self.lock();
        d.soundboard.profiles.retain(|p| p.id != id);
        self.save_soundboard(&d)
    }

    // ------------------------------------------------------------------
    // Test recording (before / after)
    // ------------------------------------------------------------------

    pub fn start_test_recording(&self, seconds: f32) -> ApiResult<()> {
        Ok(self.engine.start_recording(seconds)?)
    }

    fn recording_clip(&self, which: &str) -> ApiResult<Arc<SoundData>> {
        let (before, after) = self
            .engine
            .last_recording()
            .ok_or_else(|| ApiError::new("no_recording", "Record a test first."))?;
        Ok(if which == "before" { before } else { after })
    }

    pub fn play_test_recording(&self, which: &str) -> ApiResult<()> {
        let clip = self.recording_clip(which)?;
        let (device, vol) = {
            let d = self.lock();
            (
                d.settings.audio.monitor_output.clone(),
                d.settings.audio.monitor_volume.max(0.2),
            )
        };
        Ok(self.engine.preview(clip, vol, device)?)
    }

    pub fn save_test_recording(&self, which: &str, path: &Path) -> ApiResult<()> {
        let clip = self.recording_clip(which)?;
        vs_engine::sound::write_wav(path, &clip)?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Profiles
    // ------------------------------------------------------------------

    pub fn save_profile(&self, name: String, icon: String) -> ApiResult<GameProfile> {
        let mut d = self.lock();
        let p = GameProfile {
            name: name.trim().to_string(),
            icon,
            mic: d.settings.mic,
            voice: d.settings.voice.clone(),
            mic_volume: d.settings.audio.mic_volume,
            soundboard_volume: d.settings.audio.soundboard_volume,
            push_to_talk_enabled: d.settings.hotkeys.push_to_talk_enabled,
            ..Default::default()
        };
        d.profiles.push(p.clone());
        d.settings.active_profile = Some(p.id.clone());
        self.save_profiles(&d)?;
        self.save_settings(&d);
        Ok(p)
    }

    pub fn apply_profile(&self, id: &str) -> ApiResult<AppSettings> {
        let profile = {
            let d = self.lock();
            builtin_profiles()
                .into_iter()
                .chain(d.profiles.iter().cloned())
                .find(|p| p.id == id)
                .ok_or_else(|| ApiError::new("not_found", "profile not found"))?
        };
        if let Some(sp) = &profile.soundboard_profile {
            let _ = self.load_soundboard_profile(sp);
        }
        let mut d = self.lock();
        d.settings.mic = profile.mic;
        d.settings.voice = profile.voice;
        d.settings.audio.mic_volume = profile.mic_volume;
        d.settings.audio.soundboard_volume = profile.soundboard_volume;
        d.settings.hotkeys.push_to_talk_enabled = profile.push_to_talk_enabled;
        d.settings.active_profile = Some(profile.id);
        self.apply_controls(&d);
        self.engine.set_params(dsp_params(&d));
        self.save_settings(&d);
        Ok(d.settings.clone())
    }

    pub fn update_profile(&self, profile: GameProfile) -> ApiResult<GameProfile> {
        let mut d = self.lock();
        let Some(slot) = d.profiles.iter_mut().find(|p| p.id == profile.id) else {
            return Err(ApiError::new("not_found", "profile not found"));
        };
        *slot = profile.clone();
        self.save_profiles(&d)?;
        Ok(profile)
    }

    pub fn delete_profile(&self, id: &str) -> ApiResult<()> {
        let mut d = self.lock();
        d.profiles.retain(|p| p.id != id);
        if d.settings.active_profile.as_deref() == Some(id) {
            d.settings.active_profile = None;
        }
        self.save_profiles(&d)?;
        self.save_settings(&d);
        Ok(())
    }

    pub fn export_profile(&self, id: &str, path: &Path) -> ApiResult<()> {
        let d = self.lock();
        let p = builtin_profiles()
            .into_iter()
            .chain(d.profiles.iter().cloned())
            .find(|p| p.id == id)
            .ok_or_else(|| ApiError::new("not_found", "profile not found"))?;
        write_export(path, FORMAT_PROFILE, &p)?;
        Ok(())
    }

    pub fn import_profile(&self, path: &Path) -> ApiResult<GameProfile> {
        let mut p: GameProfile =
            read_export(path, FORMAT_PROFILE).map_err(|e| ApiError::new("invalid_file", e))?;
        p.id = new_id("g_");
        p.created_at = now_ms();
        p.soundboard_profile = None;
        let mut d = self.lock();
        d.profiles.push(p.clone());
        self.save_profiles(&d)?;
        Ok(p)
    }

    pub fn export_all(&self, path: &Path) -> ApiResult<()> {
        let d = self.lock();
        let b = Backup {
            settings: d.settings.clone(),
            presets: d.presets.clone(),
            profiles: d.profiles.clone(),
            soundboard: d.soundboard.clone(),
        };
        write_export(path, FORMAT_BACKUP, &b)?;
        Ok(())
    }

    /// Restore a backup. Device selections are kept from this machine (ids differ across PCs) and
    /// sound entries whose files are missing are skipped.
    pub fn import_all(&self, path: &Path) -> ApiResult<AppSettings> {
        let b: Backup =
            read_export(path, FORMAT_BACKUP).map_err(|e| ApiError::new("invalid_file", e))?;
        let mut d = self.lock();
        let devices = (
            d.settings.audio.input.clone(),
            d.settings.audio.virtual_output.clone(),
            d.settings.audio.monitor_output.clone(),
        );
        d.settings = b.settings;
        d.settings.audio.input = devices.0;
        d.settings.audio.virtual_output = devices.1;
        d.settings.audio.monitor_output = devices.2;
        d.presets = b.presets;
        d.profiles = b.profiles;
        let mut sb = b.soundboard;
        sb.sounds
            .retain(|s| self.paths.sounds_dir.join(&s.file).exists());
        d.soundboard = sb;
        self.apply_controls(&d);
        self.engine.set_params(dsp_params(&d));
        self.save_settings(&d);
        self.save_presets(&d)?;
        self.save_profiles(&d)?;
        self.save_soundboard(&d)?;
        Ok(d.settings.clone())
    }

    // ------------------------------------------------------------------
    // Diagnostics
    // ------------------------------------------------------------------

    pub fn stats_snapshot(&self) -> StatsSnapshot {
        let s = self.engine.stats();
        let ms = |f: u32| f as f32 / 48.0;
        StatsSnapshot {
            dsp_load: s.dsp_load.load(),
            dsp_load_peak: s.dsp_load_peak.load(),
            dsp_latency_ms: ms(s.dsp_latency_frames.load(Ordering::Relaxed)),
            total_latency_ms: self.engine.latency_ms(),
            input_callbacks: s.input_callbacks.load(Ordering::Relaxed),
            virtual_underruns: s.virtual_underruns.load(Ordering::Relaxed),
            monitor_underruns: s.monitor_underruns.load(Ordering::Relaxed),
            virtual_overruns: s.virtual_overruns.load(Ordering::Relaxed),
            monitor_overruns: s.monitor_overruns.load(Ordering::Relaxed),
            virtual_fill_ms: ms(s.virtual_fill_frames.load(Ordering::Relaxed)),
            monitor_fill_ms: ms(s.monitor_fill_frames.load(Ordering::Relaxed)),
            virtual_target_ms: ms(s.virtual_target_frames.load(Ordering::Relaxed)),
            monitor_target_ms: ms(s.monitor_target_frames.load(Ordering::Relaxed)),
            virtual_drift_ppm: s.virtual_drift_ppm.load(),
            monitor_drift_ppm: s.monitor_drift_ppm.load(),
            stream_errors: s.stream_errors.load(Ordering::Relaxed),
            feedback_trips: s.feedback_trips.load(Ordering::Relaxed),
        }
    }

    pub fn diagnostics(&self) -> Diagnostics {
        let devices = list_devices();
        let d = self.snapshot();
        let a = &d.settings.audio;
        let resolve = |r: &Option<vs_engine::DeviceRef>, list: &[vs_engine::DeviceInfo]| match r {
            Some(r) => Some(r.name.clone()),
            None => list.iter().find(|x| x.is_default).map(|x| x.name.clone()),
        };
        let input = resolve(&a.input, &devices.inputs);
        let monitor = resolve(&a.monitor_output, &devices.outputs);
        let monitor_type = devices
            .outputs
            .iter()
            .find(|o| Some(&o.name) == monitor.as_ref())
            .map(|o| o.device_type.clone());
        let virt = a.virtual_output.as_ref().map(|r| r.name.clone());
        let mut issues = routing::validate(&RoutingPlan {
            input_name: input.as_deref(),
            virtual_output_name: virt.as_deref(),
            monitor_name: monitor.as_deref(),
            monitor_type: monitor_type.as_deref(),
            monitor_enabled: a.monitor_enabled,
        });
        let missing = |r: &Option<vs_engine::DeviceRef>, list: &[vs_engine::DeviceInfo]| {
            r.as_ref()
                .filter(|r| !list.iter().any(|x| x.id == r.id || x.name == r.name))
                .map(|r| r.name.clone())
        };
        for (r, list) in [
            (&a.input, &devices.inputs),
            (&a.virtual_output, &devices.outputs),
            (&a.monitor_output, &devices.outputs),
        ] {
            if let Some(name) = missing(r, list) {
                issues.push(RoutingIssue {
                    severity: routing::Severity::Error,
                    code: "device_missing",
                    detail: format!("'{name}' is not connected."),
                });
            }
        }
        if !devices.virtual_cable.installed {
            issues.push(RoutingIssue {
                severity: routing::Severity::Info,
                code: "vb_cable_missing",
                detail: "VB-CABLE is not installed; other apps cannot use the processed voice yet."
                    .into(),
            });
        }
        if devices.inputs.is_empty() {
            issues.push(RoutingIssue {
                severity: routing::Severity::Error,
                code: "no_inputs",
                detail: "No microphone detected. Check Windows privacy settings and cables.".into(),
            });
        }
        Diagnostics {
            app: self.app_info(),
            status: self.status(),
            stats: self.stats_snapshot(),
            issues,
            hotkey_errors: self.hotkey_errors.lock().unwrap().clone(),
            sound_count: d.soundboard.sounds.len(),
            preset_count: d.presets.len(),
            profile_count: d.profiles.len(),
            devices,
        }
    }
}

pub fn dsp_params(d: &Data) -> DspParams {
    DspParams {
        mic: d.settings.mic,
        voice: d.settings.voice.settings,
        voice_enabled: d.settings.voice.enabled,
    }
}

/// Called on the engine control thread. Must never block on the engine (see module docs).
fn on_engine_event(core: &Weak<Core>, emit: &Emit, ev: EngineEvent) {
    match ev {
        EngineEvent::Status(s) => emit("engine-status", json!(s)),
        EngineEvent::RecordingFinished { seconds } => {
            emit("recording-finished", json!({ "seconds": seconds }))
        }
        EngineEvent::PreviewFinished => emit("preview-finished", json!({})),
        EngineEvent::FeedbackProtection => {
            emit("feedback-protection", json!({}));
            // Persist "monitoring off" without blocking the engine thread.
            if let Some(core) = core.upgrade() {
                std::thread::spawn(move || {
                    let mut d = core.lock();
                    d.settings.audio.monitor_enabled = false;
                    core.save_settings(&d);
                    core.notify_settings(&d);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    fn core(name: &str) -> (Arc<Core>, Arc<StdMutex<Vec<String>>>) {
        let base = std::env::temp_dir().join(format!("vs-core-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = Paths::new(base.join("config"), base.join("data")).unwrap();
        let events = Arc::new(StdMutex::new(Vec::new()));
        let ev = events.clone();
        let emit: Emit = Arc::new(move |name, _| ev.lock().unwrap().push(name.to_string()));
        (Core::new(paths, emit), events)
    }

    fn wav(path: &Path, seconds: f32) {
        let n = (48_000.0 * seconds) as usize;
        let s: Vec<f32> = (0..n).map(|i| 0.2 * (i as f32 * 0.05).sin()).collect();
        std::fs::write(path, vs_engine::sound::wav_bytes(&s, 1, 48_000)).unwrap();
    }

    #[test]
    fn presets_apply_save_update_delete_persist() {
        let (c, _) = core("presets");
        let v = c.apply_preset("builtin:robot").unwrap();
        assert_eq!(v.active_preset, "builtin:robot");
        assert!(c.apply_preset("builtin:nope").is_err());
        let mut voice = v.settings;
        voice.reverb.enabled = true;
        let p = c
            .save_user_preset(
                "My Robot".into(),
                "bot".into(),
                Some("builtin:robot".into()),
                voice,
            )
            .unwrap();
        assert_eq!(
            c.lock().settings.voice.active_preset,
            format!("user:{}", p.id)
        );
        let mut p2 = p.clone();
        p2.name = "Renamed".into();
        c.update_user_preset(p2).unwrap();
        // Reload from disk.
        let reloaded: PresetFile = load_json(&c.paths.presets());
        assert_eq!(reloaded.presets[0].name, "Renamed");
        assert!(reloaded.presets[0].voice.reverb.enabled);
        c.delete_user_preset(&p.id).unwrap();
        assert!(c.lock().presets.is_empty());
        assert_eq!(c.lock().settings.voice.active_preset, "builtin:natural");
    }

    #[test]
    fn cycling_presets_wraps_around() {
        let (c, events) = core("cycle");
        c.apply_preset("builtin:natural").unwrap();
        let v = c.cycle_preset(-1).unwrap();
        assert_eq!(v.active_preset, "builtin:gaming");
        let v = c.cycle_preset(1).unwrap();
        assert_eq!(v.active_preset, "builtin:natural");
        assert!(events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e == "settings-changed"));
    }

    #[test]
    fn hotkey_toggles_change_engine_controls() {
        let (c, _) = core("toggles");
        assert!(c.toggle_mute());
        assert!(c.engine.controls().muted.load(Ordering::Relaxed));
        assert!(!c.toggle_mute());
        c.set_noise_mode(NoiseMode::Strong);
        assert_eq!(c.toggle_noise(), NoiseMode::Off);
        assert_eq!(
            c.toggle_noise(),
            NoiseMode::Strong,
            "restores previous mode"
        );
        assert!(!c.toggle_voice());
        assert!(c.toggle_voice());
        c.set_ptt_pressed(true);
        assert!(c.engine.controls().ptt_pressed.load(Ordering::Relaxed));
    }

    #[test]
    fn soundboard_import_update_delete_and_profiles() {
        let (c, _) = core("sb");
        let dir = std::env::temp_dir().join(format!("vs-core-src-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("airhorn.wav");
        wav(&good, 0.5);
        let bad = dir.join("broken.mp3");
        std::fs::write(&bad, b"nope").unwrap();
        let cat = c.add_category("Memes".into()).unwrap();
        let res = c.import_sounds(vec![good.clone(), bad], Some(cat.id.clone()));
        assert_eq!(res.imported.len(), 1);
        assert_eq!(res.errors.len(), 1);
        let s = &res.imported[0];
        assert_eq!(s.name, "airhorn");
        assert!((s.duration - 0.5).abs() < 0.01);
        assert!(c.paths.sounds_dir.join(&s.file).exists());

        let mut e = s.clone();
        e.volume = 5.0;
        e.hotkey = Some("Control+Digit1".into());
        let u = c.update_sound(e).unwrap();
        assert_eq!(u.volume, 2.0, "volume clamped");
        assert_eq!(u.file, s.file, "file cannot be changed from the UI");

        // Playing requires a running engine.
        assert_eq!(c.play_sound(&s.id).unwrap_err().code, "not_running");

        let prof = c.save_soundboard_profile("Stream".into()).unwrap();
        c.delete_category(&cat.id).unwrap();
        assert!(c.lock().soundboard.sounds[0].category.is_none());
        c.delete_sound(&s.id).unwrap();
        // File is kept because the saved profile references it.
        assert!(c.paths.sounds_dir.join(&s.file).exists());
        let restored = c.load_soundboard_profile(&prof.id).unwrap();
        assert_eq!(restored.sounds.len(), 1);
        assert_eq!(
            c.sound_id_for_key(sound_key(&s.id)).as_deref(),
            Some(s.id.as_str())
        );
    }

    #[test]
    fn profiles_save_apply_export_import() {
        let (c, _) = core("profiles");
        c.apply_preset("builtin:demon").unwrap();
        c.set_noise_mode(NoiseMode::Strong);
        let p = c
            .save_profile("Horror game".into(), "skull".into())
            .unwrap();
        c.apply_preset("builtin:natural").unwrap();
        c.set_noise_mode(NoiseMode::Low);
        let s = c.apply_profile(&p.id).unwrap();
        assert_eq!(s.voice.active_preset, "builtin:demon");
        assert_eq!(s.mic.noise.mode, NoiseMode::Strong);
        let s = c.apply_profile("builtin:chat").unwrap();
        assert_eq!(s.mic.noise.mode, NoiseMode::Low);

        let file = c.paths.config_dir.join("horror.vsprofile");
        c.export_profile(&p.id, &file).unwrap();
        let imported = c.import_profile(&file).unwrap();
        assert_ne!(imported.id, p.id);
        assert_eq!(imported.name, "Horror game");
        assert_eq!(c.lock().profiles.len(), 2);
        assert!(c.import_presets(&file).is_err(), "wrong file type rejected");
    }

    #[test]
    fn backup_roundtrip_keeps_local_devices() {
        let (c, _) = core("backup");
        c.save_user_preset("A".into(), "star".into(), None, Default::default())
            .unwrap();
        c.set_language("en");
        let mut prefs = c.lock().settings.audio.clone();
        prefs.input = Some(vs_engine::DeviceRef {
            id: "mic-1".into(),
            name: "Mic".into(),
        });
        c.update_audio(prefs).unwrap();
        let file = c.paths.config_dir.join("backup.vsbackup");
        c.export_all(&file).unwrap();

        let (c2, _) = core("backup2");
        let s = c2.import_all(&file).unwrap();
        assert_eq!(s.language, "en");
        assert!(s.audio.input.is_none(), "device ids are machine-specific");
        assert_eq!(c2.lock().presets.len(), 1);
    }

    #[test]
    fn settings_survive_restart() {
        let base = std::env::temp_dir().join(format!("vs-core-{}-restart", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk = || {
            let paths = Paths::new(base.join("config"), base.join("data")).unwrap();
            Core::new(paths, Arc::new(|_, _| {}))
        };
        {
            let c = mk();
            c.apply_preset("builtin:telephone").unwrap();
            let mut a = c.lock().settings.audio.clone();
            a.mic_volume = 0.42;
            c.update_audio(a).unwrap();
            c.complete_wizard();
        }
        let c = mk();
        let d = c.snapshot();
        assert_eq!(d.settings.voice.active_preset, "builtin:telephone");
        assert_eq!(d.settings.audio.mic_volume, 0.42);
        assert!(d.settings.wizard_completed);
        assert_eq!(c.engine.controls().mic_volume.load(), 0.42);
    }

    #[test]
    fn diagnostics_report_missing_cable_and_devices() {
        let (c, _) = core("diag");
        let mut a = c.lock().settings.audio.clone();
        a.virtual_output = Some(vs_engine::DeviceRef {
            id: "gone".into(),
            name: "CABLE Input (VB-Audio Virtual Cable)".into(),
        });
        c.update_audio(a).unwrap();
        let d = c.diagnostics();
        let codes: Vec<_> = d.issues.iter().map(|i| i.code).collect();
        assert!(codes.contains(&"device_missing") || d.devices.virtual_cable.installed);
        assert!(!d.app.version.is_empty());
    }

    #[test]
    fn sound_keys_are_stable_and_nonzero() {
        assert_eq!(sound_key("abc"), sound_key("abc"));
        assert_ne!(sound_key("abc"), sound_key("abd"));
        assert_ne!(sound_key(""), 0);
    }
}

#[cfg(test)]
mod fixture {
    /// Writes the default bootstrap payload used by the browser-preview UI (`src/lib/fixtures`).
    /// `VS_FIXTURE=path cargo test -p voice-studio dump_bootstrap_fixture -- --ignored`
    #[test]
    #[ignore]
    fn dump_bootstrap_fixture() {
        let Ok(path) = std::env::var("VS_FIXTURE") else {
            return;
        };
        let base = std::env::temp_dir().join(format!("vs-fixture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = super::Paths::new(base.join("c"), base.join("d")).unwrap();
        let core = super::Core::new(paths, std::sync::Arc::new(|_, _| {}));
        let mut b = serde_json::to_value(core.bootstrap()).unwrap();
        b["devices"] = serde_json::json!({ "host": "Preview", "inputs": [], "outputs": [],
            "virtualCable": { "installed": false, "playbackDevice": null, "recordingDevice": null } });
        b["app"] = serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "configDir": "", "dataDir": "", "os": "browser" });
        std::fs::write(path, serde_json::to_string(&b).unwrap()).unwrap();
    }
}

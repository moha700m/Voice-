//! Local persistence: settings, user presets, soundboard and profiles as JSON files in the user's
//! application config directory. No account or cloud service is involved.
//!
//! Writes are atomic (write to a temporary file, then rename). A corrupt file is moved aside to
//! `*.corrupt-<timestamp>` and replaced by defaults instead of crashing the app.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use vs_engine::vs_dsp::{MicSettings, VoiceSettings};
use vs_engine::{DeviceRef, InputChannel, PerformanceProfile};

pub const SETTINGS_VERSION: u32 = 1;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Short random-looking unique id (time + counter, hex). No external crate needed.
pub fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let c = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut h = t ^ (c.wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ (std::process::id() as u64) << 32;
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    format!("{prefix}{h:016x}")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioPrefs {
    pub input: Option<DeviceRef>,
    pub virtual_output: Option<DeviceRef>,
    pub monitor_output: Option<DeviceRef>,
    /// Hear your own processed voice in the monitor device.
    pub monitor_enabled: bool,
    /// Hear soundboard sounds in the monitor device.
    pub hear_soundboard: bool,
    pub input_gain_db: f32,
    pub mic_volume: f32,
    pub output_volume: f32,
    pub monitor_volume: f32,
    pub soundboard_volume: f32,
    pub profile: PerformanceProfile,
    pub input_channel: InputChannel,
    pub feedback_protection: bool,
    /// Start processing automatically when the app launches.
    pub auto_start: bool,
    /// Keep running in the system tray when the window is closed.
    pub close_to_tray: bool,
}

impl Default for AudioPrefs {
    fn default() -> Self {
        Self {
            input: None,
            virtual_output: None,
            monitor_output: None,
            monitor_enabled: false,
            hear_soundboard: true,
            input_gain_db: 0.0,
            mic_volume: 1.0,
            output_volume: 1.0,
            monitor_volume: 0.8,
            soundboard_volume: 0.8,
            profile: PerformanceProfile::Balanced,
            input_channel: InputChannel::Mix,
            feedback_protection: true,
            auto_start: false,
            close_to_tray: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HotkeySettings {
    pub push_to_talk_enabled: bool,
    pub push_to_talk: Option<String>,
    pub toggle_mute: Option<String>,
    pub toggle_noise: Option<String>,
    pub toggle_voice: Option<String>,
    pub next_preset: Option<String>,
    pub prev_preset: Option<String>,
    pub stop_sounds: Option<String>,
    /// Shortcuts that switch directly to a preset (preset id → accelerator).
    pub presets: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceState {
    /// `builtin:<id>` or `user:<id>`.
    pub active_preset: String,
    pub enabled: bool,
    pub settings: VoiceSettings,
}

impl Default for VoiceState {
    fn default() -> Self {
        Self {
            active_preset: "builtin:natural".into(),
            enabled: true,
            settings: vs_engine::vs_dsp::presets::builtin("natural")
                .map(|p| p.voice)
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub version: u32,
    pub language: String,
    pub audio: AudioPrefs,
    pub mic: MicSettings,
    pub voice: VoiceState,
    pub hotkeys: HotkeySettings,
    pub muted: bool,
    pub wizard_completed: bool,
    pub active_profile: Option<String>,
    /// Noise mode restored by the "toggle noise suppression" hotkey.
    pub last_noise_mode: vs_engine::vs_dsp::NoiseMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            language: "ar".into(),
            audio: AudioPrefs::default(),
            mic: MicSettings::default(),
            voice: VoiceState::default(),
            hotkeys: HotkeySettings::default(),
            muted: false,
            wizard_completed: false,
            active_profile: None,
            last_noise_mode: vs_engine::vs_dsp::NoiseMode::Medium,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UserPreset {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub based_on: Option<String>,
    pub voice: VoiceSettings,
    pub created_at: u64,
}

impl Default for UserPreset {
    fn default() -> Self {
        Self {
            id: new_id("p_"),
            name: "My preset".into(),
            icon: "sparkles".into(),
            based_on: None,
            voice: VoiceSettings::default(),
            created_at: now_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundEntry {
    pub id: String,
    pub name: String,
    /// File name inside the app's `sounds` directory.
    pub file: String,
    pub category: Option<String>,
    pub volume: f32,
    pub hotkey: Option<String>,
    pub color: String,
    pub duration: f32,
}

impl Default for SoundEntry {
    fn default() -> Self {
        Self {
            id: new_id("s_"),
            name: String::new(),
            file: String::new(),
            category: None,
            volume: 1.0,
            hotkey: None,
            color: "violet".into(),
            duration: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Category {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundboardProfile {
    pub id: String,
    pub name: String,
    pub categories: Vec<Category>,
    pub sounds: Vec<SoundEntry>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundboardData {
    pub categories: Vec<Category>,
    pub sounds: Vec<SoundEntry>,
    pub profiles: Vec<SoundboardProfile>,
}

/// A saved "game / app profile": complete microphone + voice configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub mic: MicSettings,
    pub voice: VoiceState,
    pub mic_volume: f32,
    pub soundboard_volume: f32,
    pub push_to_talk_enabled: bool,
    pub soundboard_profile: Option<String>,
    pub created_at: u64,
}

impl Default for GameProfile {
    fn default() -> Self {
        Self {
            id: new_id("g_"),
            name: "Profile".into(),
            icon: "gamepad".into(),
            mic: MicSettings::default(),
            voice: VoiceState::default(),
            mic_volume: 1.0,
            soundboard_volume: 0.8,
            push_to_talk_enabled: false,
            soundboard_profile: None,
            created_at: now_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PresetFile {
    pub presets: Vec<UserPreset>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileFile {
    pub profiles: Vec<GameProfile>,
}

/// Envelope used for exported files so imports can be validated.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportEnvelope<T> {
    pub format: String,
    pub version: u32,
    pub app: String,
    pub data: T,
}

pub const FORMAT_PRESETS: &str = "voice-studio/presets";
pub const FORMAT_PROFILE: &str = "voice-studio/profile";
pub const FORMAT_BACKUP: &str = "voice-studio/backup";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Backup {
    pub settings: AppSettings,
    pub presets: Vec<UserPreset>,
    pub profiles: Vec<GameProfile>,
    pub soundboard: SoundboardData,
}

/// Paths of every persisted file.
#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub sounds_dir: PathBuf,
}

impl Paths {
    pub fn new(config_dir: PathBuf, data_dir: PathBuf) -> std::io::Result<Self> {
        let sounds_dir = data_dir.join("sounds");
        fs::create_dir_all(&config_dir)?;
        fs::create_dir_all(&sounds_dir)?;
        Ok(Self {
            config_dir,
            data_dir,
            sounds_dir,
        })
    }
    pub fn settings(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }
    pub fn presets(&self) -> PathBuf {
        self.config_dir.join("presets.json")
    }
    pub fn soundboard(&self) -> PathBuf {
        self.config_dir.join("soundboard.json")
    }
    pub fn profiles(&self) -> PathBuf {
        self.config_dir.join("profiles.json")
    }
}

/// Load JSON, falling back to defaults. Corrupt files are preserved for inspection.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                log::error!("{} is corrupt ({e}); using defaults", path.display());
                let aside = path.with_extension(format!("corrupt-{}", now_ms()));
                let _ = fs::rename(path, aside);
                T::default()
            }
        },
        Err(_) => T::default(),
    }
}

/// Atomically write pretty JSON.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(value)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

pub fn write_export<T: Serialize>(path: &Path, format: &str, data: T) -> std::io::Result<()> {
    let env = ExportEnvelope {
        format: format.into(),
        version: 1,
        app: format!("Voice Studio {}", env!("CARGO_PKG_VERSION")),
        data,
    };
    save_json(path, &env)
}

pub fn read_export<T: DeserializeOwned>(path: &Path, format: &str) -> Result<T, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let env: ExportEnvelope<T> =
        serde_json::from_str(&text).map_err(|e| format!("not a valid Voice Studio file: {e}"))?;
    if env.format != format {
        return Err(format!(
            "this file contains '{}', expected '{format}'",
            env.format
        ));
    }
    Ok(env.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vs-storage-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn settings_roundtrip() {
        let d = dir("rt");
        let p = d.join("settings.json");
        let mut s = AppSettings::default();
        s.language = "en".into();
        s.audio.mic_volume = 0.5;
        s.voice.active_preset = "builtin:deep".into();
        s.hotkeys
            .presets
            .insert("builtin:robot".into(), "Control+Alt+KeyR".into());
        save_json(&p, &s).unwrap();
        let back: AppSettings = load_json(&p);
        assert_eq!(s, back);
    }

    #[test]
    fn corrupt_file_falls_back_and_is_kept() {
        let d = dir("corrupt");
        let p = d.join("settings.json");
        fs::write(&p, "{ not json").unwrap();
        let s: AppSettings = load_json(&p);
        assert_eq!(s, AppSettings::default());
        assert!(!p.exists());
        assert!(fs::read_dir(&d).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("corrupt")));
    }

    #[test]
    fn partial_and_old_files_load_with_defaults() {
        let d = dir("partial");
        let p = d.join("settings.json");
        fs::write(&p, r#"{"language":"en","audio":{"micVolume":0.3}}"#).unwrap();
        let s: AppSettings = load_json(&p);
        assert_eq!(s.language, "en");
        assert_eq!(s.audio.mic_volume, 0.3);
        assert_eq!(s.audio.output_volume, 1.0);
        assert!(s.voice.enabled);
    }

    #[test]
    fn preset_export_import_validates_format() {
        let d = dir("export");
        let p = d.join("presets.vspreset");
        let presets = vec![UserPreset {
            name: "Mine".into(),
            ..Default::default()
        }];
        write_export(&p, FORMAT_PRESETS, &presets).unwrap();
        let back: Vec<UserPreset> = read_export(&p, FORMAT_PRESETS).unwrap();
        assert_eq!(back, presets);
        assert!(read_export::<Vec<UserPreset>>(&p, FORMAT_PROFILE).is_err());
        fs::write(&p, "garbage").unwrap();
        assert!(read_export::<Vec<UserPreset>>(&p, FORMAT_PRESETS).is_err());
    }

    #[test]
    fn ids_are_unique() {
        let ids: std::collections::HashSet<_> = (0..10_000).map(|_| new_id("x")).collect();
        assert_eq!(ids.len(), 10_000);
    }
}

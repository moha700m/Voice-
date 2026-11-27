//! System-wide keyboard shortcuts (work while a game or Discord has focus).
//!
//! Accelerators use `KeyboardEvent.code` names joined with `+`, e.g. `Control+Shift+KeyM`,
//! `Alt+Digit1`, `F13`, `Backquote`. On Windows the shortcut is reserved system-wide while
//! registered, so other apps will not receive that key combination.

use crate::core::Core;
use crate::state::AppState;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    PushToTalk,
    ToggleMute,
    ToggleNoise,
    ToggleVoice,
    NextPreset,
    PrevPreset,
    StopSounds,
    Preset(String),
    Sound(String),
}

impl Action {
    pub fn label(&self) -> String {
        match self {
            Action::PushToTalk => "pushToTalk".into(),
            Action::ToggleMute => "toggleMute".into(),
            Action::ToggleNoise => "toggleNoise".into(),
            Action::ToggleVoice => "toggleVoice".into(),
            Action::NextPreset => "nextPreset".into(),
            Action::PrevPreset => "prevPreset".into(),
            Action::StopSounds => "stopSounds".into(),
            Action::Preset(id) => format!("preset:{id}"),
            Action::Sound(id) => format!("sound:{id}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyError {
    pub accelerator: String,
    pub action: String,
    pub message: String,
}

#[derive(Default)]
pub struct HotkeyRegistry {
    map: Mutex<HashMap<u32, Action>>,
}

/// Collect every configured (accelerator, action) pair from the current data.
pub fn bindings(core: &Core) -> Vec<(String, Action)> {
    let d = core.snapshot();
    let h = &d.settings.hotkeys;
    let mut out = Vec::new();
    let mut push = |a: &Option<String>, act: Action| {
        if let Some(a) = a.as_ref().filter(|a| !a.trim().is_empty()) {
            out.push((a.clone(), act));
        }
    };
    if h.push_to_talk_enabled {
        push(&h.push_to_talk, Action::PushToTalk);
    }
    push(&h.toggle_mute, Action::ToggleMute);
    push(&h.toggle_noise, Action::ToggleNoise);
    push(&h.toggle_voice, Action::ToggleVoice);
    push(&h.next_preset, Action::NextPreset);
    push(&h.prev_preset, Action::PrevPreset);
    push(&h.stop_sounds, Action::StopSounds);
    for (preset, accel) in &h.presets {
        push(&Some(accel.clone()), Action::Preset(preset.clone()));
    }
    for s in &d.soundboard.sounds {
        push(&s.hotkey, Action::Sound(s.id.clone()));
    }
    out
}

/// (Re)register all shortcuts. Returns problems (invalid, duplicated or taken by another app).
pub fn register_all<R: Runtime>(app: &AppHandle<R>) -> Vec<HotkeyError> {
    let state = app.state::<AppState>();
    let core = &state.core;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut map = HashMap::new();
    let mut errors = Vec::new();
    for (accel, action) in bindings(core) {
        let shortcut = match Shortcut::from_str(&accel) {
            Ok(s) => s,
            Err(e) => {
                errors.push(HotkeyError {
                    accelerator: accel,
                    action: action.label(),
                    message: format!("invalid shortcut: {e}"),
                });
                continue;
            }
        };
        if let Some(existing) = map.get(&shortcut.id()) {
            errors.push(HotkeyError {
                accelerator: accel,
                action: action.label(),
                message: format!("already used by {}", Action::label(existing)),
            });
            continue;
        }
        if let Err(e) = gs.register(shortcut) {
            errors.push(HotkeyError {
                accelerator: accel,
                action: action.label(),
                message: format!("could not register (in use by another program?): {e}"),
            });
            continue;
        }
        map.insert(shortcut.id(), action);
    }
    *state.hotkeys.map.lock().unwrap() = map;
    *core.hotkey_errors.lock().unwrap() = errors
        .iter()
        .map(|e| format!("{} ({}): {}", e.accelerator, e.action, e.message))
        .collect();
    errors
}

/// Global shortcut handler (installed on the plugin builder).
pub fn handle<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, event: ShortcutEvent) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let action = state
        .hotkeys
        .map
        .lock()
        .unwrap()
        .get(&shortcut.id())
        .cloned();
    let Some(action) = action else {
        return;
    };
    let core = state.core.clone();
    let pressed = event.state == ShortcutState::Pressed;
    if action == Action::PushToTalk {
        core.set_ptt_pressed(pressed);
        return;
    }
    if !pressed {
        return;
    }
    // Run actions off the shortcut thread: some of them touch the engine.
    let label = action.label();
    let app = app.clone();
    std::thread::spawn(move || {
        let result: Result<(), String> = match action {
            Action::ToggleMute => {
                core.toggle_mute();
                Ok(())
            }
            Action::ToggleNoise => {
                core.toggle_noise();
                Ok(())
            }
            Action::ToggleVoice => {
                core.toggle_voice();
                Ok(())
            }
            Action::NextPreset => core.cycle_preset(1).map(|_| ()).map_err(|e| e.message),
            Action::PrevPreset => core.cycle_preset(-1).map(|_| ()).map_err(|e| e.message),
            Action::StopSounds => {
                core.stop_all_sounds();
                Ok(())
            }
            Action::Preset(id) => core
                .apply_preset(&id)
                .map(|_| {
                    let s = core.snapshot().settings;
                    core.emit("settings-changed", json!(s));
                })
                .map_err(|e| e.message),
            Action::Sound(id) => core.play_sound(&id).map_err(|e| e.message),
            Action::PushToTalk => Ok(()),
        };
        let _ = &app;
        core.emit("hotkey", json!({ "action": label, "error": result.err() }));
    });
}

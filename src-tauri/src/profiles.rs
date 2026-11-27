//! Built-in gaming / application profile templates.

use crate::storage::{GameProfile, VoiceState};
use vs_engine::vs_dsp::{presets, MicSettings, NoiseMode};

fn voice(preset: &str) -> VoiceState {
    VoiceState {
        active_preset: format!("builtin:{preset}"),
        enabled: true,
        settings: presets::builtin(preset)
            .map(|p| p.voice)
            .unwrap_or_default(),
    }
}

pub fn builtin_profiles() -> Vec<GameProfile> {
    let mut fps_mic = MicSettings::default();
    fps_mic.noise.mode = NoiseMode::Strong;
    fps_mic.agc.enabled = true;
    fps_mic.compressor.threshold_db = -24.0;
    fps_mic.compressor.ratio = 4.0;

    let mut stream_mic = MicSettings::default();
    stream_mic.noise.mode = NoiseMode::Medium;
    stream_mic.deesser.enabled = true;
    stream_mic.agc.enabled = true;

    let mut chat_mic = MicSettings::default();
    chat_mic.noise.mode = NoiseMode::Low;

    let mut rp_mic = MicSettings::default();
    rp_mic.noise.mode = NoiseMode::Medium;

    vec![
        GameProfile {
            id: "builtin:fps".into(),
            name: "Competitive FPS".into(),
            icon: "crosshair".into(),
            mic: fps_mic,
            voice: voice("gaming"),
            push_to_talk_enabled: false,
            ..Default::default()
        },
        GameProfile {
            id: "builtin:streaming".into(),
            name: "Streaming".into(),
            icon: "broadcast".into(),
            mic: stream_mic,
            voice: voice("narrator"),
            ..Default::default()
        },
        GameProfile {
            id: "builtin:chat".into(),
            name: "Casual chat".into(),
            icon: "chat".into(),
            mic: chat_mic,
            voice: voice("natural"),
            ..Default::default()
        },
        GameProfile {
            id: "builtin:roleplay".into(),
            name: "Roleplay".into(),
            icon: "mask".into(),
            mic: rp_mic,
            voice: voice("demon"),
            ..Default::default()
        },
    ]
}

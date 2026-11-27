//! Built-in voice presets. Every preset is a real processing chain built from the effect library.
//! Display names/descriptions are localised in the UI using the preset `id`.

use crate::params::*;
use crate::spectral::SpectralMode;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinPreset {
    pub id: &'static str,
    pub category: &'static str,
    pub icon: &'static str,
    pub voice: VoiceSettings,
}

fn pitch(semitones: f32, formant: f32) -> PitchParams {
    PitchParams {
        enabled: true,
        semitones,
        formant,
        ..Default::default()
    }
}

fn shelf(gain_db: f32, freq_hz: f32) -> ShelfParams {
    ShelfParams {
        enabled: true,
        gain_db,
        freq_hz,
    }
}

fn reverb(size: f32, damping: f32, mix: f32) -> ReverbParams {
    ReverbParams {
        enabled: true,
        size,
        damping,
        mix,
        ..Default::default()
    }
}

fn band(mode: BandMode) -> BandFilterParams {
    BandFilterParams {
        enabled: true,
        mode,
        mix: 1.0,
    }
}

/// All built-in presets in display order.
pub fn builtin_presets() -> Vec<BuiltinPreset> {
    let base = VoiceSettings::default();
    let mut v = Vec::with_capacity(20);
    let mut add = |id, category, icon, voice| {
        v.push(BuiltinPreset {
            id,
            category,
            icon,
            voice,
        })
    };

    add(
        "natural",
        "natural",
        "mic",
        VoiceSettings {
            clarity: 0.2,
            ..base
        },
    );
    add(
        "deep",
        "natural",
        "waves",
        VoiceSettings {
            pitch: pitch(-4.0, -2.5),
            bass: shelf(3.0, 130.0),
            ..base
        },
    );
    add(
        "very_deep",
        "natural",
        "mountain",
        VoiceSettings {
            pitch: pitch(-8.0, -4.0),
            bass: shelf(4.0, 120.0),
            ..base
        },
    );
    add(
        "female",
        "character",
        "sparkles",
        VoiceSettings {
            pitch: pitch(5.0, 3.0),
            treble: shelf(2.0, 6_000.0),
            clarity: 0.3,
            ..base
        },
    );
    add(
        "male",
        "character",
        "user",
        VoiceSettings {
            pitch: pitch(-5.0, -3.0),
            bass: shelf(2.0, 140.0),
            ..base
        },
    );
    add(
        "child",
        "character",
        "baby",
        VoiceSettings {
            pitch: pitch(7.0, 5.0),
            treble: shelf(2.0, 6_000.0),
            ..base
        },
    );
    add(
        "robot",
        "machine",
        "bot",
        VoiceSettings {
            pitch: PitchParams {
                enabled: true,
                mode: SpectralMode::Robot,
                robot_pitch_hz: 105.0,
                ..Default::default()
            },
            robot: RobotParams {
                enabled: true,
                freq_hz: 70.0,
                depth: 0.3,
            },
            flanger: FlangerParams {
                enabled: true,
                rate_hz: 0.1,
                depth_ms: 1.0,
                feedback: 0.5,
                mix: 0.3,
            },
            ..base
        },
    );
    add(
        "alien",
        "creature",
        "orbit",
        VoiceSettings {
            pitch: pitch(3.0, 6.0),
            robot: RobotParams {
                enabled: true,
                freq_hz: 380.0,
                depth: 0.25,
            },
            phaser: PhaserParams {
                enabled: true,
                rate_hz: 0.6,
                depth: 0.8,
                feedback: 0.6,
                mix: 0.5,
            },
            reverb: reverb(0.3, 0.3, 0.15),
            ..base
        },
    );
    add(
        "monster",
        "creature",
        "skull",
        VoiceSettings {
            pitch: pitch(-10.0, -5.0),
            distortion: DistortionParams {
                enabled: true,
                kind: DistortionKind::Soft,
                drive_db: 10.0,
                tone_hz: 4_500.0,
                mix: 0.35,
            },
            bass: shelf(4.0, 120.0),
            reverb: reverb(0.5, 0.5, 0.15),
            ..base
        },
    );
    add(
        "demon",
        "creature",
        "flame",
        VoiceSettings {
            pitch: pitch(-8.0, -2.0),
            distortion: DistortionParams {
                enabled: true,
                kind: DistortionKind::Fuzz,
                drive_db: 14.0,
                tone_hz: 4_000.0,
                mix: 0.4,
            },
            chorus: ChorusParams {
                enabled: true,
                rate_hz: 0.3,
                depth_ms: 6.0,
                mix: 0.5,
            },
            bass: shelf(5.0, 110.0),
            reverb: reverb(0.8, 0.6, 0.3),
            ..base
        },
    );
    add(
        "radio",
        "device",
        "radio",
        VoiceSettings {
            band: band(BandMode::Radio),
            clarity: 0.2,
            ..base
        },
    );
    add(
        "telephone",
        "device",
        "phone",
        VoiceSettings {
            band: band(BandMode::Telephone),
            ..base
        },
    );
    add(
        "walkie_talkie",
        "device",
        "walkie",
        VoiceSettings {
            band: band(BandMode::WalkieTalkie),
            ..base
        },
    );
    add(
        "megaphone",
        "device",
        "megaphone",
        VoiceSettings {
            band: band(BandMode::Megaphone),
            echo: EchoParams {
                enabled: true,
                time_ms: 90.0,
                feedback: 0.2,
                damping_hz: 3_000.0,
                mix: 0.15,
            },
            reverb: reverb(0.25, 0.5, 0.1),
            ..base
        },
    );
    add(
        "helium",
        "fun",
        "balloon",
        VoiceSettings {
            pitch: pitch(8.0, 7.0),
            ..base
        },
    );
    add(
        "chipmunk",
        "fun",
        "squirrel",
        VoiceSettings {
            pitch: pitch(12.0, 9.0),
            ..base
        },
    );
    add(
        "anime",
        "character",
        "star",
        VoiceSettings {
            pitch: pitch(6.0, 4.0),
            treble: shelf(3.0, 7_000.0),
            clarity: 0.6,
            reverb: reverb(0.35, 0.4, 0.12),
            ..base
        },
    );
    add(
        "electronic",
        "machine",
        "cpu",
        VoiceSettings {
            bitcrush: BitcrushParams {
                enabled: true,
                bits: 7.0,
                downsample: 3.0,
                mix: 0.45,
            },
            phaser: PhaserParams {
                enabled: true,
                rate_hz: 1.2,
                depth: 0.9,
                feedback: 0.5,
                mix: 0.6,
            },
            robot: RobotParams {
                enabled: true,
                freq_hz: 220.0,
                depth: 0.2,
            },
            ..base
        },
    );
    add(
        "narrator",
        "natural",
        "book",
        VoiceSettings {
            pitch: pitch(-2.0, -1.0),
            bass: shelf(3.0, 130.0),
            clarity: 0.5,
            reverb: ReverbParams {
                enabled: true,
                size: 0.25,
                damping: 0.5,
                mix: 0.1,
                predelay_ms: 10.0,
                ..Default::default()
            },
            ..base
        },
    );
    add(
        "gaming",
        "natural",
        "gamepad",
        VoiceSettings {
            clarity: 0.6,
            bass: shelf(2.0, 140.0),
            treble: shelf(1.5, 7_000.0),
            eq: EqParams {
                enabled: true,
                bands: [0.0, -2.0, 0.0, 2.0, 1.0],
            },
            ..base
        },
    );
    v
}

/// Look up a built-in preset by id.
pub fn builtin(id: &str) -> Option<BuiltinPreset> {
    builtin_presets().into_iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_unique_presets() {
        let p = builtin_presets();
        assert_eq!(p.len(), 20);
        let mut ids: Vec<_> = p.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 20);
        assert!(builtin("robot").is_some());
        assert!(builtin("nope").is_none());
    }

    #[test]
    fn every_non_natural_preset_changes_something() {
        let base = VoiceSettings::default();
        for p in builtin_presets() {
            assert_ne!(p.voice, base, "preset {} is identical to defaults", p.id);
        }
    }
}

//! Serializable parameter structures shared by the DSP chain, the engine, the desktop backend and
//! (via JSON) the React UI. Every struct is `Copy` so a complete parameter set can be handed to the
//! audio thread through a lock-free queue without allocating.
//!
//! All structs use `#[serde(default)]` so settings files written by older versions keep loading.

use crate::spectral::SpectralMode;
use serde::{Deserialize, Serialize};

macro_rules! params {
    ($(#[$m:meta])* pub struct $name:ident { $($(#[$fm:meta])* pub $f:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct $name { $($(#[$fm])* pub $f: $t),* }
        impl Default for $name {
            fn default() -> Self { Self { $($f: $d),* } }
        }
    };
}

// ---------------------------------------------------------------------------
// Microphone processing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseMode {
    Off,
    Low,
    #[default]
    Medium,
    Strong,
}

params! {
    /// Noise suppression. `mode` selects a preset; `custom = true` uses the advanced values.
    pub struct NoiseParams {
        pub mode: NoiseMode = NoiseMode::Medium,
        pub custom: bool = false,
        /// 0..1 blend towards the fully denoised (RNNoise) signal.
        pub strength: f32 = 0.93,
        /// Extra attenuation between words driven by voice-activity detection.
        pub vad_gate: bool = true,
        pub vad_threshold: f32 = 0.5,
        pub vad_gate_range_db: f32 = -14.0,
        /// Stationary-noise (Wiener) post filter for residual fan/room hiss.
        pub stationary: bool = true,
        pub stationary_floor_db: f32 = -10.0,
    }
}

/// Effective noise-suppression settings after applying the selected mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedNoise {
    pub enabled: bool,
    pub strength: f32,
    pub vad_gate: bool,
    pub vad_threshold: f32,
    pub vad_gate_range_db: f32,
    pub stationary: bool,
    pub stationary_floor_db: f32,
}

impl NoiseParams {
    pub fn resolve(&self) -> ResolvedNoise {
        let r = |enabled,
                 strength,
                 vad_gate,
                 vad_threshold,
                 vad_gate_range_db,
                 stationary,
                 stationary_floor_db| {
            ResolvedNoise {
                enabled,
                strength,
                vad_gate,
                vad_threshold,
                vad_gate_range_db,
                stationary,
                stationary_floor_db,
            }
        };
        match self.mode {
            NoiseMode::Off => r(false, 0.0, false, 0.5, 0.0, false, 0.0),
            _ if self.custom => r(
                true,
                self.strength.clamp(0.0, 1.0),
                self.vad_gate,
                self.vad_threshold.clamp(0.05, 0.95),
                self.vad_gate_range_db.clamp(-60.0, 0.0),
                self.stationary,
                self.stationary_floor_db.clamp(-40.0, 0.0),
            ),
            NoiseMode::Low => r(true, 0.75, true, 0.5, -6.0, false, 0.0),
            NoiseMode::Medium => r(true, 0.93, true, 0.5, -14.0, true, -10.0),
            NoiseMode::Strong => r(true, 1.0, true, 0.55, -36.0, true, -22.0),
        }
    }
}

params! {
    pub struct HpfParams {
        pub enabled: bool = true,
        pub freq_hz: f32 = 80.0,
    }
}

params! {
    pub struct GateParams {
        pub enabled: bool = false,
        pub threshold_db: f32 = -50.0,
        pub attack_ms: f32 = 1.0,
        pub hold_ms: f32 = 120.0,
        pub release_ms: f32 = 150.0,
        pub range_db: f32 = -50.0,
    }
}

params! {
    pub struct ExpanderParams {
        pub enabled: bool = true,
        pub threshold_db: f32 = -52.0,
        pub ratio: f32 = 2.0,
        pub range_db: f32 = -15.0,
    }
}

params! {
    pub struct AgcParams {
        pub enabled: bool = false,
        pub target_db: f32 = -20.0,
        pub max_gain_db: f32 = 12.0,
    }
}

params! {
    /// Microphone EQ: low shelf 100 Hz, peaks at 250 Hz / 1 kHz / 3.5 kHz, high shelf 10 kHz.
    pub struct MicEqParams {
        pub enabled: bool = false,
        pub bands: [f32; 5] = [0.0; 5],
    }
}

params! {
    pub struct DeesserParams {
        pub enabled: bool = false,
        pub freq_hz: f32 = 6_500.0,
        pub threshold_db: f32 = -30.0,
        pub max_reduction_db: f32 = -9.0,
    }
}

params! {
    pub struct CompressorParams {
        pub enabled: bool = true,
        pub threshold_db: f32 = -22.0,
        pub ratio: f32 = 3.0,
        pub knee_db: f32 = 6.0,
        pub attack_ms: f32 = 5.0,
        pub release_ms: f32 = 90.0,
        pub makeup_db: f32 = 4.0,
    }
}

params! {
    pub struct LimiterParams {
        pub enabled: bool = true,
        pub ceiling_db: f32 = -1.0,
    }
}

params! {
    /// Complete microphone enhancement chain.
    pub struct MicSettings {
        pub noise: NoiseParams = NoiseParams::default(),
        pub hpf: HpfParams = HpfParams::default(),
        pub gate: GateParams = GateParams::default(),
        pub expander: ExpanderParams = ExpanderParams::default(),
        pub agc: AgcParams = AgcParams::default(),
        pub eq: MicEqParams = MicEqParams::default(),
        pub deesser: DeesserParams = DeesserParams::default(),
        pub compressor: CompressorParams = CompressorParams::default(),
        pub limiter: LimiterParams = LimiterParams::default(),
    }
}

// ---------------------------------------------------------------------------
// Voice effects
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistortionKind {
    #[default]
    Soft,
    Hard,
    Fuzz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandMode {
    #[default]
    Radio,
    Telephone,
    WalkieTalkie,
    Megaphone,
}

params! {
    pub struct PitchParams {
        pub enabled: bool = false,
        /// Pitch shift in semitones (-12..12).
        pub semitones: f32 = 0.0,
        /// Formant shift in semitones (-12..12). 0 keeps the natural vocal tract character.
        pub formant: f32 = 0.0,
        pub mode: SpectralMode = SpectralMode::Normal,
        pub robot_pitch_hz: f32 = 110.0,
    }
}

params! {
    pub struct RobotParams {
        pub enabled: bool = false,
        pub freq_hz: f32 = 50.0,
        pub depth: f32 = 0.6,
    }
}

params! {
    pub struct DistortionParams {
        pub enabled: bool = false,
        pub kind: DistortionKind = DistortionKind::Soft,
        pub drive_db: f32 = 12.0,
        pub tone_hz: f32 = 6_000.0,
        pub mix: f32 = 0.6,
    }
}

params! {
    pub struct BitcrushParams {
        pub enabled: bool = false,
        pub bits: f32 = 8.0,
        pub downsample: f32 = 4.0,
        pub mix: f32 = 0.7,
    }
}

params! {
    pub struct BandFilterParams {
        pub enabled: bool = false,
        pub mode: BandMode = BandMode::Radio,
        pub mix: f32 = 1.0,
    }
}

params! {
    /// Voice EQ: 100 Hz, 400 Hz, 1 kHz, 3 kHz, 8 kHz (dB).
    pub struct EqParams {
        pub enabled: bool = false,
        pub bands: [f32; 5] = [0.0; 5],
    }
}

params! {
    pub struct ShelfParams {
        pub enabled: bool = false,
        pub gain_db: f32 = 6.0,
        pub freq_hz: f32 = 150.0,
    }
}

params! {
    pub struct ChorusParams {
        pub enabled: bool = false,
        pub rate_hz: f32 = 0.8,
        pub depth_ms: f32 = 3.0,
        pub mix: f32 = 0.5,
    }
}

params! {
    pub struct FlangerParams {
        pub enabled: bool = false,
        pub rate_hz: f32 = 0.25,
        pub depth_ms: f32 = 2.5,
        pub feedback: f32 = 0.6,
        pub mix: f32 = 0.5,
    }
}

params! {
    pub struct PhaserParams {
        pub enabled: bool = false,
        pub rate_hz: f32 = 0.4,
        pub depth: f32 = 0.7,
        pub feedback: f32 = 0.5,
        pub mix: f32 = 0.5,
    }
}

params! {
    pub struct EchoParams {
        pub enabled: bool = false,
        pub time_ms: f32 = 320.0,
        pub feedback: f32 = 0.35,
        pub damping_hz: f32 = 5_000.0,
        pub mix: f32 = 0.35,
    }
}

params! {
    pub struct DelayParams {
        pub enabled: bool = false,
        pub time_ms: f32 = 240.0,
        pub feedback: f32 = 0.4,
        pub mix: f32 = 0.3,
        pub ping_pong: bool = true,
    }
}

params! {
    pub struct ReverbParams {
        pub enabled: bool = false,
        pub size: f32 = 0.55,
        pub damping: f32 = 0.4,
        pub width: f32 = 1.0,
        pub mix: f32 = 0.25,
        pub predelay_ms: f32 = 15.0,
    }
}

params! {
    pub struct StereoParams {
        pub enabled: bool = false,
        pub width: f32 = 1.4,
        pub haas_ms: f32 = 8.0,
    }
}

params! {
    /// Complete voice effect configuration (one preset).
    pub struct VoiceSettings {
        pub pitch: PitchParams = PitchParams::default(),
        pub robot: RobotParams = RobotParams::default(),
        pub distortion: DistortionParams = DistortionParams::default(),
        pub bitcrush: BitcrushParams = BitcrushParams::default(),
        pub band: BandFilterParams = BandFilterParams::default(),
        pub eq: EqParams = EqParams::default(),
        pub bass: ShelfParams = ShelfParams { enabled: false, gain_db: 0.0, freq_hz: 150.0 },
        pub treble: ShelfParams = ShelfParams { enabled: false, gain_db: 0.0, freq_hz: 6_000.0 },
        /// 0..1 presence / air enhancement.
        pub clarity: f32 = 0.0,
        pub chorus: ChorusParams = ChorusParams::default(),
        pub flanger: FlangerParams = FlangerParams::default(),
        pub phaser: PhaserParams = PhaserParams::default(),
        pub echo: EchoParams = EchoParams::default(),
        pub delay: DelayParams = DelayParams::default(),
        pub reverb: ReverbParams = ReverbParams::default(),
        pub stereo: StereoParams = StereoParams::default(),
        /// 0..1 global effect intensity (scales shifts, drives and wet mixes).
        pub intensity: f32 = 1.0,
        /// Post-effect level trim (dB).
        pub output_gain_db: f32 = 0.0,
    }
}

params! {
    /// Everything the DSP chain needs.
    pub struct DspParams {
        pub mic: MicSettings = MicSettings::default(),
        pub voice: VoiceSettings = VoiceSettings::default(),
        pub voice_enabled: bool = true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_and_partial_load() {
        let p = DspParams::default();
        let json = serde_json::to_string(&p).unwrap();
        let back: DspParams = serde_json::from_str(&json).unwrap();
        assert_eq!(p, back);
        // Missing fields fall back to defaults (forward compatibility).
        let partial: VoiceSettings =
            serde_json::from_str(r#"{"pitch":{"enabled":true,"semitones":-5}}"#).unwrap();
        assert!(partial.pitch.enabled);
        assert_eq!(partial.pitch.semitones, -5.0);
        assert_eq!(partial.pitch.formant, 0.0);
        assert_eq!(partial.intensity, 1.0);
    }

    #[test]
    fn noise_modes_resolve_monotonically() {
        let mut n = NoiseParams::default();
        let mut last = -1.0;
        let mut last_range = 1.0;
        for mode in [NoiseMode::Low, NoiseMode::Medium, NoiseMode::Strong] {
            n.mode = mode;
            let r = n.resolve();
            assert!(r.enabled);
            assert!(r.strength > last);
            assert!(r.vad_gate_range_db < last_range);
            last = r.strength;
            last_range = r.vad_gate_range_db;
        }
        n.mode = NoiseMode::Off;
        assert!(!n.resolve().enabled);
        n.mode = NoiseMode::Strong;
        assert!(n.resolve().vad_gate && n.resolve().stationary);
    }

    #[test]
    fn enums_use_snake_case() {
        assert_eq!(
            serde_json::to_string(&BandMode::WalkieTalkie).unwrap(),
            "\"walkie_talkie\""
        );
        assert_eq!(
            serde_json::to_string(&NoiseMode::Strong).unwrap(),
            "\"strong\""
        );
    }
}

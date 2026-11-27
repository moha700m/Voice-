//! RNNoise-based neural noise suppression (via the pure-Rust `nnnoiseless` port).
//!
//! RNNoise works on 10 ms frames at 48 kHz and has 10 ms of look-ahead, so the stage adds a fixed
//! 20 ms of latency while active. When it is switched off the stage crossfades back to the
//! undelayed dry signal and stops running entirely (zero latency, zero CPU).

use crate::util::{db_to_lin, time_coeff, Smoothed};
use nnnoiseless::DenoiseState;

/// RNNoise frame size (480 samples = 10 ms @ 48 kHz).
pub const FRAME: usize = DenoiseState::FRAME_SIZE;
/// Total latency of the stage while active (framing + RNNoise look-ahead).
pub const LATENCY: usize = 2 * FRAME;

const PCM_SCALE: f32 = 32_768.0;

/// Runtime configuration of the suppressor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DenoiseConfig {
    pub enabled: bool,
    /// 0..1 blend between the original (0) and fully denoised (1) signal.
    pub strength: f32,
    /// Extra attenuation between words, driven by RNNoise's voice-activity probability.
    pub vad_gate: bool,
    /// VAD probability (0..1) above which audio is treated as voice.
    pub vad_threshold: f32,
    /// Attenuation applied by the VAD gate when no voice is detected (dB, negative).
    pub vad_gate_range_db: f32,
}

impl Default for DenoiseConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            strength: 0.9,
            vad_gate: false,
            vad_threshold: 0.5,
            vad_gate_range_db: -30.0,
        }
    }
}

pub struct NoiseSuppressor {
    state: Box<DenoiseState<'static>>,
    inbuf: [f32; FRAME],
    outbuf: [f32; FRAME],
    pos: usize,
    dry: [f32; LATENCY],
    dry_pos: usize,
    cfg: DenoiseConfig,
    strength: Smoothed,
    /// Linear crossfade between bypass (0) and processed path (1).
    active: f32,
    active_step: f32,
    active_on: bool,
    warmup: usize,
    running: bool,
    vad: f32,
    hold_frames: u32,
    voice: bool,
    gate_gain: f32,
    gate_open_c: f32,
    gate_close_c: f32,
}

impl NoiseSuppressor {
    /// `sr` must be 48 kHz (the engine always runs its DSP at 48 kHz).
    pub fn new(sr: f32) -> Self {
        Self {
            state: DenoiseState::new(),
            inbuf: [0.0; FRAME],
            outbuf: [0.0; FRAME],
            pos: 0,
            dry: [0.0; LATENCY],
            dry_pos: 0,
            cfg: DenoiseConfig::default(),
            strength: Smoothed::new(0.9, 30.0, sr),
            active: 0.0,
            active_step: 1.0 / (0.012 * sr),
            active_on: false,
            warmup: LATENCY + FRAME,
            running: false,
            vad: 0.0,
            hold_frames: 0,
            voice: false,
            gate_gain: 1.0,
            gate_open_c: time_coeff(3.0, sr),
            gate_close_c: time_coeff(80.0, sr),
        }
    }

    pub fn configure(&mut self, cfg: DenoiseConfig) {
        self.strength.set_target(cfg.strength.clamp(0.0, 1.0));
        if cfg.enabled && !self.running {
            // (Re)start from a clean state; ramp in only once RNNoise produces real output.
            self.reset_state();
            self.running = true;
            self.warmup = LATENCY + FRAME;
            self.active = 0.0;
        }
        if !cfg.enabled {
            self.active_on = false;
        } else if self.warmup == 0 {
            self.active_on = true;
        }
        self.cfg = cfg;
    }

    /// Clears our own buffers. The RNNoise state itself is not re-created (that would allocate on
    /// the audio thread); its stale history is flushed during the warm-up period, which is muted.
    fn reset_state(&mut self) {
        self.inbuf = [0.0; FRAME];
        self.outbuf = [0.0; FRAME];
        self.dry = [0.0; LATENCY];
        self.pos = 0;
        self.dry_pos = 0;
        self.gate_gain = 1.0;
        self.vad = 0.0;
        self.voice = false;
        self.hold_frames = 0;
    }

    /// Latency currently introduced (0 when bypassed).
    pub fn latency(&self) -> usize {
        if self.running {
            LATENCY
        } else {
            0
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Last RNNoise voice activity probability (0..1).
    pub fn vad(&self) -> f32 {
        self.vad
    }

    /// True while voice is detected (with a short hold), used to gate the AGC.
    pub fn voice_active(&self) -> bool {
        self.voice
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if !self.running {
            return x;
        }
        // Frame-based RNNoise processing.
        self.inbuf[self.pos] = x * PCM_SCALE;
        let wet = self.outbuf[self.pos] * (1.0 / PCM_SCALE);
        self.pos += 1;
        if self.pos == FRAME {
            self.pos = 0;
            let input = self.inbuf;
            self.vad = self.state.process_frame(&mut self.outbuf, &input);
            if self.vad >= self.cfg.vad_threshold {
                self.voice = true;
                self.hold_frames = 15;
            } else if self.hold_frames > 0 {
                self.hold_frames -= 1;
            } else {
                self.voice = false;
            }
        }
        // Dry signal delayed to line up with the denoised output.
        let dry_delayed = self.dry[self.dry_pos];
        self.dry[self.dry_pos] = x;
        self.dry_pos += 1;
        if self.dry_pos == LATENCY {
            self.dry_pos = 0;
        }

        let s = self.strength.next();
        let mut y = dry_delayed + (wet - dry_delayed) * s;

        let gate_target = if self.cfg.vad_gate && !self.voice {
            db_to_lin(self.cfg.vad_gate_range_db.min(0.0))
        } else {
            1.0
        };
        let c = if gate_target > self.gate_gain {
            self.gate_open_c
        } else {
            self.gate_close_c
        };
        self.gate_gain = gate_target + (self.gate_gain - gate_target) * c;
        y *= self.gate_gain;

        if self.warmup > 0 {
            self.warmup -= 1;
            if self.warmup == 0 && self.cfg.enabled {
                self.active_on = true;
            }
        }
        self.active = if self.active_on {
            (self.active + self.active_step).min(1.0)
        } else {
            (self.active - self.active_step).max(0.0)
        };
        let out = x + (y - x) * self.active;
        if !self.cfg.enabled && self.active == 0.0 && self.warmup == 0 {
            self.running = false;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::{lin_to_db, Rng};
    use std::f32::consts::PI;

    const SR: f32 = 48_000.0;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// A crude voiced "speech-like" signal: glottal pulse train shaped by vowel formants,
    /// with syllable-rate amplitude modulation.
    pub(crate) fn synthetic_voice(n: usize, f0: f32) -> Vec<f32> {
        use crate::biquad::{Biquad, FilterKind};
        let mut f1 = Biquad::design(FilterKind::BandPass, SR, 700.0, 5.0, 0.0);
        let mut f2 = Biquad::design(FilterKind::BandPass, SR, 1_220.0, 6.0, 0.0);
        let mut f3 = Biquad::design(FilterKind::BandPass, SR, 2_600.0, 8.0, 0.0);
        let mut phase = 0.0f32;
        (0..n)
            .map(|i| {
                let t = i as f32 / SR;
                let vib = 1.0 + 0.02 * (2.0 * PI * 5.0 * t).sin();
                phase += f0 * vib / SR;
                let pulse = if phase >= 1.0 {
                    phase -= 1.0;
                    1.0
                } else {
                    0.0
                };
                let env = 0.5 - 0.5 * (2.0 * PI * 3.0 * t).cos();
                let s = f1.process(pulse) * 1.0 + f2.process(pulse) * 0.6 + f3.process(pulse) * 0.3;
                s * env * 4.0
            })
            .collect()
    }

    #[test]
    fn reports_expected_latency_with_impulse() {
        let mut ns = NoiseSuppressor::new(SR);
        ns.configure(DenoiseConfig {
            enabled: true,
            strength: 0.0, // pure (delayed) dry path => exact impulse position
            ..Default::default()
        });
        // Impulse well after the warm-up crossfade has completed.
        let n = 24 * FRAME;
        let mut out = vec![0.0; n];
        for (i, o) in out.iter_mut().enumerate() {
            let x = if i == 12 * FRAME { 1.0 } else { 0.0 };
            *o = ns.process(x);
        }
        let peak = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .unwrap()
            .0;
        assert_eq!(peak, 12 * FRAME + LATENCY);
    }

    #[test]
    fn denoised_path_is_time_aligned_with_dry_path() {
        // Correlate the wet output with the delayed input: maximum must be at lag 0,
        // otherwise blending dry/wet would comb-filter.
        let voice = synthetic_voice(48_000, 140.0);
        let mut ns = NoiseSuppressor::new(SR);
        ns.configure(DenoiseConfig {
            enabled: true,
            strength: 1.0,
            ..Default::default()
        });
        let out: Vec<f32> = voice.iter().map(|&x| ns.process(x)).collect();
        let mut best = (0i32, f32::MIN);
        for lag in -40i32..=40 {
            let mut acc = 0.0;
            for i in 20_000..40_000usize {
                let j = (i as i32 - LATENCY as i32 - lag) as usize;
                acc += out[i] * voice[j];
            }
            if acc > best.1 {
                best = (lag, acc);
            }
        }
        assert!(best.0.abs() <= 2, "best lag {}", best.0);
    }

    #[test]
    fn strongly_attenuates_stationary_noise() {
        let mut rng = Rng::new(99);
        let noise: Vec<f32> = (0..48_000 * 3)
            .map(|_| (rng.next_f32() * 2.0 - 1.0) * 0.05)
            .collect();
        let mut ns = NoiseSuppressor::new(SR);
        ns.configure(DenoiseConfig {
            enabled: true,
            strength: 1.0,
            vad_gate: true,
            ..Default::default()
        });
        let out: Vec<f32> = noise.iter().map(|&x| ns.process(x)).collect();
        let tail = 48_000;
        let red = lin_to_db(rms(&out[out.len() - tail..]) / rms(&noise[noise.len() - tail..]));
        assert!(red < -20.0, "noise only reduced by {red} dB");
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    #[ignore = "tuning helper: prints reduction per strength"]
    fn print_reduction_table() {
        let mut rng = Rng::new(5);
        let noise: Vec<f32> = (0..48_000 * 3)
            .map(|_| (rng.next_f32() * 2.0 - 1.0) * 0.03)
            .collect();
        for strength in [0.6, 0.7, 0.8, 0.9, 0.95, 1.0] {
            for gate in [false, true] {
                let mut ns = NoiseSuppressor::new(SR);
                ns.configure(DenoiseConfig {
                    enabled: true,
                    strength,
                    vad_gate: gate,
                    ..Default::default()
                });
                let out: Vec<f32> = noise.iter().map(|&x| ns.process(x)).collect();
                let red = lin_to_db(rms(&out[96_000..]) / rms(&noise[96_000..]));
                println!("strength {strength} gate {gate}: {red:.1} dB");
            }
        }
    }

    #[test]
    fn strength_controls_reduction_amount() {
        let mut rng = Rng::new(5);
        let noise: Vec<f32> = (0..48_000 * 3)
            .map(|_| (rng.next_f32() * 2.0 - 1.0) * 0.05)
            .collect();
        let mut reduction = Vec::new();
        for strength in [0.5, 0.9, 1.0] {
            let mut ns = NoiseSuppressor::new(SR);
            ns.configure(DenoiseConfig {
                enabled: true,
                strength,
                ..Default::default()
            });
            let out: Vec<f32> = noise.iter().map(|&x| ns.process(x)).collect();
            reduction.push(lin_to_db(rms(&out[96_000..]) / rms(&noise[96_000..])));
        }
        assert!(
            reduction[0] > reduction[1] && reduction[1] > reduction[2],
            "{reduction:?}"
        );
        assert!(reduction[0] > -8.0 && reduction[0] < -3.0, "{reduction:?}");
    }

    #[test]
    fn bypass_is_transparent_and_stops_processing() {
        let mut ns = NoiseSuppressor::new(SR);
        ns.configure(DenoiseConfig {
            enabled: true,
            ..Default::default()
        });
        for _ in 0..4_800 {
            ns.process(0.1);
        }
        ns.configure(DenoiseConfig {
            enabled: false,
            ..Default::default()
        });
        for _ in 0..4_800 {
            ns.process(0.1);
        }
        assert!(!ns.is_running());
        assert_eq!(ns.latency(), 0);
        assert_eq!(ns.process(0.25), 0.25);
    }
}

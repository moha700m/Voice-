//! The complete voice processing chain: microphone enhancement followed by the voice effects.
//!
//! ```text
//! mic ─► HPF ─► RNNoise (+VAD gate) ─► gate ─► expander ─► AGC ─► EQ ─► de-esser ─► compressor
//!     ─► [voice] pitch/formant/robot ─► ring-mod ─► distortion ─► bitcrush ─► band filter
//!     ─► EQ ─► bass ─► treble ─► clarity ─► echo ─► (stereo) chorus ─► flanger ─► phaser
//!     ─► delay ─► reverb ─► stereo widener ─► output trim ─► limiter ─► L/R
//! ```
//!
//! Construction allocates; [`DspChain::set_params`] and [`DspChain::process`] never do.

use crate::biquad::{Biquad, Coeffs, FilterKind};
use crate::denoise::{DenoiseConfig, NoiseSuppressor};
use crate::dynamics::{Agc, Compressor, DeEsser, Envelope, Expander, Limiter, NoiseGate};
use crate::effects::*;
use crate::params::*;
use crate::spectral::SpectralVoice;
use crate::util::{db_to_lin, sanitize, semitones_to_ratio, Smoothed};
use crate::wiener::WienerDenoiser;

/// Live values exposed to the UI (gain reduction meters, VAD, latency).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Telemetry {
    pub vad: f32,
    pub voice_active: bool,
    pub gate_open: bool,
    pub expander_gr_db: f32,
    pub compressor_gr_db: f32,
    pub deesser_gr_db: f32,
    pub agc_gain_db: f32,
    pub limiter_gr_db: f32,
    pub latency_samples: usize,
}

pub struct DspChain {
    sr: f32,
    params: DspParams,
    // Microphone stage.
    hpf: [Biquad; 2],
    hpf_t: Toggle,
    ns: NoiseSuppressor,
    wiener: WienerDenoiser,
    gate: NoiseGate,
    gate_t: Toggle,
    expander: Expander,
    expander_t: Toggle,
    agc: Agc,
    agc_t: Toggle,
    level_env: Envelope,
    mic_eq: [Biquad; 5],
    mic_eq_t: Toggle,
    deesser: DeEsser,
    deesser_t: Toggle,
    comp: Compressor,
    comp_t: Toggle,
    // Voice stage.
    voice_t: Toggle,
    spectral: SpectralVoice,
    ring: RingMod,
    ring_t: Toggle,
    dist: Distortion,
    dist_t: Toggle,
    crush: Bitcrusher,
    crush_t: Toggle,
    band: BandFilter,
    band_t: Toggle,
    eq: [Biquad; 5],
    eq_t: Toggle,
    bass: Biquad,
    bass_t: Toggle,
    treble: Biquad,
    treble_t: Toggle,
    clarity: [Biquad; 3],
    clarity_t: Toggle,
    echo: Echo,
    echo_t: Toggle,
    chorus: Chorus,
    chorus_t: Toggle,
    flanger: Flanger,
    flanger_t: Toggle,
    phaser: Phaser,
    phaser_t: Toggle,
    delay: PingPongDelay,
    delay_t: Toggle,
    reverb: Reverb,
    reverb_t: Toggle,
    stereo: StereoEnhancer,
    stereo_t: Toggle,
    out_gain: Smoothed,
    limiter: Limiter,
    limiter_t: Toggle,
}

const MIC_EQ_FREQS: [f32; 5] = [100.0, 250.0, 1_000.0, 3_500.0, 10_000.0];
const VOICE_EQ_FREQS: [f32; 5] = [100.0, 400.0, 1_000.0, 3_000.0, 8_000.0];

fn eq_coeffs(sr: f32, freqs: &[f32; 5], gains: &[f32; 5], scale: f32) -> [Coeffs; 5] {
    let mut c = [Coeffs::identity(); 5];
    for i in 0..5 {
        let g = (gains[i] * scale).clamp(-18.0, 18.0);
        let kind = match i {
            0 => FilterKind::LowShelf,
            4 => FilterKind::HighShelf,
            _ => FilterKind::Peak,
        };
        let q = if i == 0 || i == 4 { 0.707 } else { 1.0 };
        c[i] = Coeffs::new(kind, sr, freqs[i], q, g);
    }
    c
}

impl DspChain {
    /// `fft_size` controls the pitch shifter resolution/latency (768 = low latency, 1024 = default).
    pub fn new(sample_rate: f32, fft_size: usize) -> Self {
        let sr = sample_rate;
        let ramp = 12.0;
        let mut chain = Self {
            sr,
            params: DspParams::default(),
            hpf: [Biquad::default(); 2],
            hpf_t: Toggle::new(sr, ramp),
            ns: NoiseSuppressor::new(sr),
            wiener: WienerDenoiser::new(sr),
            gate: NoiseGate::new(sr),
            gate_t: Toggle::new(sr, ramp),
            expander: Expander::new(sr),
            expander_t: Toggle::new(sr, ramp),
            agc: Agc::new(sr),
            agc_t: Toggle::new(sr, 50.0),
            level_env: Envelope::new(5.0, 300.0, sr),
            mic_eq: [Biquad::default(); 5],
            mic_eq_t: Toggle::new(sr, ramp),
            deesser: DeEsser::new(sr),
            deesser_t: Toggle::new(sr, ramp),
            comp: Compressor::new(sr),
            comp_t: Toggle::new(sr, ramp),
            voice_t: Toggle::new(sr, 20.0),
            spectral: SpectralVoice::new(sr, fft_size),
            ring: RingMod::new(sr),
            ring_t: Toggle::new(sr, ramp),
            dist: Distortion::new(sr),
            dist_t: Toggle::new(sr, ramp),
            crush: Bitcrusher::new(),
            crush_t: Toggle::new(sr, ramp),
            band: BandFilter::new(sr),
            band_t: Toggle::new(sr, ramp),
            eq: [Biquad::default(); 5],
            eq_t: Toggle::new(sr, ramp),
            bass: Biquad::default(),
            bass_t: Toggle::new(sr, ramp),
            treble: Biquad::default(),
            treble_t: Toggle::new(sr, ramp),
            clarity: [Biquad::default(); 3],
            clarity_t: Toggle::new(sr, ramp),
            echo: Echo::new(sr, 2_000.0),
            echo_t: Toggle::new(sr, ramp),
            chorus: Chorus::new(sr),
            chorus_t: Toggle::new(sr, ramp),
            flanger: Flanger::new(sr),
            flanger_t: Toggle::new(sr, ramp),
            phaser: Phaser::new(sr),
            phaser_t: Toggle::new(sr, ramp),
            delay: PingPongDelay::new(sr, 2_000.0),
            delay_t: Toggle::new(sr, ramp),
            reverb: Reverb::new(sr),
            reverb_t: Toggle::new(sr, ramp),
            stereo: StereoEnhancer::new(sr),
            stereo_t: Toggle::new(sr, ramp),
            out_gain: Smoothed::new(1.0, 20.0, sr),
            limiter: Limiter::new(sr, 1.5),
            limiter_t: Toggle::new(sr, ramp),
        };
        let p = DspParams::default();
        chain.set_params(&p);
        chain
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    pub fn params(&self) -> &DspParams {
        &self.params
    }

    /// Apply a complete parameter set. Real-time safe (no allocation, no locks).
    pub fn set_params(&mut self, p: &DspParams) {
        let sr = self.sr;
        self.params = *p;
        let m = &p.mic;

        // --- microphone stage ---
        if self.hpf_t.set(m.hpf.enabled) {
            self.hpf.iter_mut().for_each(Biquad::reset);
        }
        let hpf = Coeffs::new(
            FilterKind::HighPass,
            sr,
            m.hpf.freq_hz.clamp(20.0, 300.0),
            0.707,
            0.0,
        );
        self.hpf.iter_mut().for_each(|b| b.set(hpf));

        let rn = m.noise.resolve();
        self.ns.configure(DenoiseConfig {
            enabled: rn.enabled,
            strength: rn.strength,
            vad_gate: rn.vad_gate,
            vad_threshold: rn.vad_threshold,
            vad_gate_range_db: rn.vad_gate_range_db,
        });
        self.wiener
            .configure(rn.enabled && rn.stationary, rn.stationary_floor_db);

        if self.gate_t.set(m.gate.enabled) {
            self.gate.reset();
        }
        self.gate.configure(
            m.gate.threshold_db.clamp(-90.0, 0.0),
            m.gate.attack_ms,
            m.gate.hold_ms,
            m.gate.release_ms,
            m.gate.range_db.clamp(-90.0, 0.0),
        );

        if self.expander_t.set(m.expander.enabled) {
            self.expander.reset();
        }
        self.expander.configure(
            m.expander.threshold_db.clamp(-90.0, 0.0),
            m.expander.ratio,
            m.expander.range_db.clamp(-60.0, 0.0),
        );

        self.agc_t.set(m.agc.enabled);
        self.agc.configure(m.agc.target_db, m.agc.max_gain_db);

        if self.mic_eq_t.set(m.eq.enabled) {
            self.mic_eq.iter_mut().for_each(Biquad::reset);
        }
        let c = eq_coeffs(sr, &MIC_EQ_FREQS, &m.eq.bands, 1.0);
        for (b, c) in self.mic_eq.iter_mut().zip(c) {
            b.set(c);
        }

        if self.deesser_t.set(m.deesser.enabled) {
            self.deesser.reset();
        }
        self.deesser.configure(
            m.deesser.freq_hz.clamp(3_000.0, 12_000.0),
            m.deesser.threshold_db.clamp(-60.0, 0.0),
            m.deesser.max_reduction_db.clamp(-24.0, 0.0),
        );

        if self.comp_t.set(m.compressor.enabled) {
            self.comp.reset();
        }
        let cp = &m.compressor;
        self.comp.configure(
            cp.threshold_db.clamp(-60.0, 0.0),
            cp.ratio,
            cp.knee_db.clamp(0.0, 24.0),
            cp.attack_ms,
            cp.release_ms,
            cp.makeup_db.clamp(-12.0, 24.0),
        );

        if self.limiter_t.set(m.limiter.enabled) {
            self.limiter.reset();
        }
        self.limiter.set_ceiling_db(m.limiter.ceiling_db);

        // --- voice stage ---
        let v = &p.voice;
        let i = v.intensity.clamp(0.0, 1.0);
        self.voice_t.set(p.voice_enabled);

        if v.pitch.enabled {
            self.spectral.configure(
                semitones_to_ratio(v.pitch.semitones.clamp(-24.0, 24.0) * i),
                semitones_to_ratio(v.pitch.formant.clamp(-24.0, 24.0) * i),
                v.pitch.mode,
                v.pitch.robot_pitch_hz,
            );
        } else {
            self.spectral
                .configure(1.0, 1.0, crate::spectral::SpectralMode::Normal, 110.0);
        }

        self.ring_t.set(v.robot.enabled);
        self.ring.configure(v.robot.freq_hz, v.robot.depth * i);

        if self.dist_t.set(v.distortion.enabled) {
            self.dist.clear();
        }
        self.dist.configure(
            v.distortion.kind,
            v.distortion.drive_db * i,
            v.distortion.tone_hz,
            v.distortion.mix * i,
        );

        if self.crush_t.set(v.bitcrush.enabled) {
            self.crush.clear();
        }
        self.crush
            .configure(v.bitcrush.bits, v.bitcrush.downsample, v.bitcrush.mix * i);

        if self.band_t.set(v.band.enabled) {
            self.band.clear();
        }
        self.band.configure(v.band.mode, v.band.mix * i);

        if self.eq_t.set(v.eq.enabled) {
            self.eq.iter_mut().for_each(Biquad::reset);
        }
        let c = eq_coeffs(sr, &VOICE_EQ_FREQS, &v.eq.bands, i);
        for (b, c) in self.eq.iter_mut().zip(c) {
            b.set(c);
        }

        if self.bass_t.set(v.bass.enabled) {
            self.bass.reset();
        }
        self.bass.set(Coeffs::new(
            FilterKind::LowShelf,
            sr,
            v.bass.freq_hz.clamp(40.0, 500.0),
            0.707,
            (v.bass.gain_db * i).clamp(-18.0, 18.0),
        ));
        if self.treble_t.set(v.treble.enabled) {
            self.treble.reset();
        }
        self.treble.set(Coeffs::new(
            FilterKind::HighShelf,
            sr,
            v.treble.freq_hz.clamp(1_500.0, 14_000.0),
            0.707,
            (v.treble.gain_db * i).clamp(-18.0, 18.0),
        ));

        let clarity = (v.clarity * i).clamp(0.0, 1.0);
        if self.clarity_t.set(clarity > 0.001) {
            self.clarity.iter_mut().for_each(Biquad::reset);
        }
        self.clarity[0].set(Coeffs::new(
            FilterKind::Peak,
            sr,
            300.0,
            1.0,
            -2.5 * clarity,
        ));
        self.clarity[1].set(Coeffs::new(
            FilterKind::Peak,
            sr,
            3_200.0,
            0.9,
            6.0 * clarity,
        ));
        self.clarity[2].set(Coeffs::new(
            FilterKind::HighShelf,
            sr,
            10_000.0,
            0.707,
            3.0 * clarity,
        ));

        if self.echo_t.set(v.echo.enabled) {
            self.echo.clear();
        }
        self.echo.configure(
            v.echo.time_ms.clamp(20.0, 2_000.0),
            v.echo.feedback,
            v.echo.mix * i,
            v.echo.damping_hz,
        );

        if self.chorus_t.set(v.chorus.enabled) {
            self.chorus.clear();
        }
        self.chorus
            .configure(v.chorus.rate_hz, v.chorus.depth_ms, v.chorus.mix * i);

        if self.flanger_t.set(v.flanger.enabled) {
            self.flanger.clear();
        }
        self.flanger.configure(
            v.flanger.rate_hz,
            v.flanger.depth_ms,
            v.flanger.feedback,
            v.flanger.mix * i,
        );

        if self.phaser_t.set(v.phaser.enabled) {
            self.phaser.clear();
        }
        self.phaser.configure(
            v.phaser.rate_hz,
            v.phaser.depth,
            v.phaser.feedback,
            v.phaser.mix * i,
        );

        if self.delay_t.set(v.delay.enabled) {
            self.delay.clear();
        }
        self.delay.configure(
            v.delay.time_ms.clamp(20.0, 2_000.0),
            v.delay.feedback,
            v.delay.mix * i,
            v.delay.ping_pong,
        );

        if self.reverb_t.set(v.reverb.enabled) {
            self.reverb.clear();
        }
        self.reverb.configure(
            v.reverb.size,
            v.reverb.damping,
            v.reverb.width,
            v.reverb.mix * i,
            v.reverb.predelay_ms,
        );

        if self.stereo_t.set(v.stereo.enabled) {
            self.stereo.clear();
        }
        self.stereo
            .configure(1.0 + (v.stereo.width - 1.0) * i, v.stereo.haas_ms);

        self.out_gain
            .set_target(db_to_lin(v.output_gain_db.clamp(-24.0, 12.0)));
    }

    /// Total algorithmic latency of the currently active stages, in samples.
    pub fn latency(&self) -> usize {
        let mut l = self.ns.latency() + self.wiener.latency();
        if !self.voice_t.is_off() {
            l += self.spectral.latency();
        }
        if !self.limiter_t.is_off() {
            l += self.limiter.latency();
        }
        l
    }

    pub fn telemetry(&self) -> Telemetry {
        Telemetry {
            vad: self.ns.vad(),
            voice_active: self.voice_active(),
            gate_open: self.gate_t.is_off() || self.gate.is_open(),
            expander_gr_db: if self.expander_t.is_off() {
                0.0
            } else {
                self.expander.gain_reduction_db()
            },
            compressor_gr_db: if self.comp_t.is_off() {
                0.0
            } else {
                self.comp.gain_reduction_db()
            },
            deesser_gr_db: if self.deesser_t.is_off() {
                0.0
            } else {
                self.deesser.gain_reduction_db()
            },
            agc_gain_db: if self.agc_t.is_off() {
                0.0
            } else {
                self.agc.gain_db()
            },
            limiter_gr_db: if self.limiter_t.is_off() {
                0.0
            } else {
                self.limiter.gain_reduction_db()
            },
            latency_samples: self.latency(),
        }
    }

    #[inline]
    fn voice_active(&self) -> bool {
        if self.ns.is_running() {
            self.ns.voice_active()
        } else {
            self.level_env.value() > db_to_lin(-45.0)
        }
    }

    /// Process a block of mono input into stereo output. All slices must have the same length.
    pub fn process(&mut self, input: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        debug_assert!(input.len() == out_l.len() && input.len() == out_r.len());
        for n in 0..input.len() {
            let (l, r) = self.process_sample(input[n]);
            out_l[n] = l;
            out_r[n] = r;
        }
    }

    #[inline]
    fn serial<F: FnMut(f32) -> f32>(t: &mut Toggle, x: f32, mut f: F) -> f32 {
        if t.is_off() {
            return x;
        }
        let m = t.next();
        let y = f(x);
        x + (y - x) * m
    }

    #[inline]
    fn serial2<F: FnMut(f32, f32) -> (f32, f32)>(
        t: &mut Toggle,
        l: f32,
        r: f32,
        mut f: F,
    ) -> (f32, f32) {
        if t.is_off() {
            return (l, r);
        }
        let m = t.next();
        let (a, b) = f(l, r);
        (l + (a - l) * m, r + (b - r) * m)
    }

    #[inline]
    pub fn process_sample(&mut self, input: f32) -> (f32, f32) {
        let mut x = sanitize(input);

        // --- microphone enhancement ---
        let hpf = &mut self.hpf;
        x = Self::serial(&mut self.hpf_t, x, |v| {
            let a = hpf[0].process(v);
            hpf[1].process(a)
        });
        // Stationary noise is removed first (its minimum-statistics tracker needs the raw,
        // stationary noise floor), then RNNoise handles non-stationary noise and transients.
        x = self.wiener.process(x);
        x = self.ns.process(x);
        self.level_env.process(x.abs());
        let gate = &mut self.gate;
        x = Self::serial(&mut self.gate_t, x, |v| gate.process(v));
        let exp = &mut self.expander;
        x = Self::serial(&mut self.expander_t, x, |v| exp.process(v));
        let voice_active = self.voice_active();
        let agc = &mut self.agc;
        x = Self::serial(&mut self.agc_t, x, |v| agc.process(v, voice_active));
        let eq = &mut self.mic_eq;
        x = Self::serial(&mut self.mic_eq_t, x, |v| {
            eq.iter_mut().fold(v, |acc, b| b.process(acc))
        });
        let de = &mut self.deesser;
        x = Self::serial(&mut self.deesser_t, x, |v| de.process(v));
        let comp = &mut self.comp;
        x = Self::serial(&mut self.comp_t, x, |v| comp.process(v));

        // --- voice effects ---
        let (mut l, mut r) = if self.voice_t.is_off() {
            (x, x)
        } else {
            let vm = self.voice_t.next();
            let mut v = self.spectral.process(x);
            let ring = &mut self.ring;
            v = Self::serial(&mut self.ring_t, v, |s| ring.process(s));
            let dist = &mut self.dist;
            v = Self::serial(&mut self.dist_t, v, |s| dist.process(s));
            let crush = &mut self.crush;
            v = Self::serial(&mut self.crush_t, v, |s| crush.process(s));
            let band = &mut self.band;
            v = Self::serial(&mut self.band_t, v, |s| band.process(s));
            let eq = &mut self.eq;
            v = Self::serial(&mut self.eq_t, v, |s| {
                eq.iter_mut().fold(s, |acc, b| b.process(acc))
            });
            let bass = &mut self.bass;
            v = Self::serial(&mut self.bass_t, v, |s| bass.process(s));
            let treble = &mut self.treble;
            v = Self::serial(&mut self.treble_t, v, |s| treble.process(s));
            let cl = &mut self.clarity;
            v = Self::serial(&mut self.clarity_t, v, |s| {
                cl.iter_mut().fold(s, |acc, b| b.process(acc))
            });
            let echo = &mut self.echo;
            v = Self::serial(&mut self.echo_t, v, |s| echo.process(s));

            let (mut a, mut b) = (v, v);
            let ch = &mut self.chorus;
            (a, b) = Self::serial2(&mut self.chorus_t, a, b, |p, q| ch.process(p, q));
            let fl = &mut self.flanger;
            (a, b) = Self::serial2(&mut self.flanger_t, a, b, |p, q| fl.process(p, q));
            let ph = &mut self.phaser;
            (a, b) = Self::serial2(&mut self.phaser_t, a, b, |p, q| ph.process(p, q));
            let dl = &mut self.delay;
            (a, b) = Self::serial2(&mut self.delay_t, a, b, |p, q| dl.process(p, q));
            if !self.reverb_t.is_off() {
                let m = self.reverb_t.next();
                let (wl, wr) = self.reverb.process(0.5 * (a + b));
                a += wl * m;
                b += wr * m;
            }
            let st = &mut self.stereo;
            (a, b) = Self::serial2(&mut self.stereo_t, a, b, |p, q| st.process(p, q));
            let g = self.out_gain.next();
            a *= g;
            b *= g;
            (x + (a - x) * vm, x + (b - x) * vm)
        };

        let lim = &mut self.limiter;
        (l, r) = Self::serial2(&mut self.limiter_t, l, r, |p, q| lim.process(p, q));
        (sanitize(l), sanitize(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::builtin_presets;
    use crate::util::{lin_to_db, Rng};
    use std::f32::consts::PI;

    const SR: f32 = 48_000.0;

    fn voice_like(n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / SR;
                let env = 0.5 - 0.5 * (2.0 * PI * 2.0 * t).cos();
                (1..=10)
                    .map(|h| (2.0 * PI * 150.0 * h as f32 * t).sin() / h as f32)
                    .sum::<f32>()
                    * 0.15
                    * env
            })
            .collect()
    }

    fn run(chain: &mut DspChain, x: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![0.0; x.len()];
        let mut r = vec![0.0; x.len()];
        for (i, block) in x.chunks(256).enumerate() {
            let s = i * 256;
            chain.process(
                block,
                &mut l[s..s + block.len()],
                &mut r[s..s + block.len()],
            );
        }
        (l, r)
    }

    #[test]
    fn every_builtin_preset_processes_cleanly() {
        let x = voice_like(48_000 * 2);
        for preset in builtin_presets() {
            let mut chain = DspChain::new(SR, 1024);
            let p = DspParams {
                voice: preset.voice,
                ..Default::default()
            };
            chain.set_params(&p);
            let (l, r) = run(&mut chain, &x);
            assert!(
                l.iter()
                    .chain(r.iter())
                    .all(|v| v.is_finite() && v.abs() <= 1.0),
                "preset {} produced invalid samples",
                preset.id
            );
            let e: f32 = l[48_000..].iter().map(|v| v * v).sum();
            assert!(e > 1.0, "preset {} is silent (energy {e})", preset.id);
        }
    }

    #[test]
    fn presets_actually_change_the_sound() {
        let x = voice_like(48_000 * 2);
        let mut natural = DspChain::new(SR, 1024);
        natural.set_params(&DspParams {
            voice: crate::presets::builtin("natural").unwrap().voice,
            ..Default::default()
        });
        let (ref_l, _) = run(&mut natural, &x);
        for id in ["deep", "robot", "telephone", "demon", "chipmunk"] {
            let mut c = DspChain::new(SR, 1024);
            c.set_params(&DspParams {
                voice: crate::presets::builtin(id).unwrap().voice,
                ..Default::default()
            });
            let (l, _) = run(&mut c, &x);
            let diff: f32 = l[48_000..]
                .iter()
                .zip(&ref_l[48_000..])
                .map(|(a, b)| (a - b) * (a - b))
                .sum();
            let energy: f32 = ref_l[48_000..].iter().map(|v| v * v).sum();
            assert!(diff > energy * 0.1, "preset {id} barely differs");
        }
    }

    #[test]
    fn voice_bypass_and_mic_chain_keep_signal_intact() {
        let mut c = DspChain::new(SR, 1024);
        let mut p = DspParams::default();
        p.voice_enabled = false;
        p.mic.noise.mode = NoiseMode::Off;
        p.mic.hpf.enabled = false;
        p.mic.expander.enabled = false;
        p.mic.compressor.enabled = false;
        p.mic.limiter.enabled = false;
        c.set_params(&p);
        // Let the default-on stages fade out.
        run(&mut c, &vec![0.0; 9_600]);
        assert_eq!(c.latency(), 0);
        let x = voice_like(4_800);
        let (l, r) = run(&mut c, &x);
        for i in 0..x.len() {
            assert!((l[i] - x[i]).abs() < 1e-6 && (r[i] - x[i]).abs() < 1e-6);
        }
    }

    fn reduction_db(noise: &[f32], mode: NoiseMode) -> f32 {
        let mut c = DspChain::new(SR, 1024);
        let mut p = DspParams::default();
        p.voice_enabled = false;
        p.mic.noise.mode = mode;
        p.mic.compressor.enabled = false;
        p.mic.expander.enabled = false;
        p.mic.limiter.enabled = false;
        c.set_params(&p);
        let (l, _) = run(&mut c, noise);
        let tail = noise.len() - 48_000;
        crate::testsig::rms_db(&l[tail..]) - crate::testsig::rms_db(&noise[tail..])
    }

    #[test]
    fn every_noise_mode_reduces_common_background_noise() {
        use crate::testsig::*;
        let n = 48_000 * 4;
        let cases = [
            ("pink", pink_noise(n, -42.0, 1)),
            ("fan", fan_noise(n, -40.0, 3)),
            ("hum", hum(n, -40.0)),
            ("keyboard", keyboard(n, 0.2, 11)),
        ];
        // Minimum reduction (dB) expected per mode: Low, Medium, Strong.
        let expect = [-4.0, -10.0, -20.0];
        for (name, sig) in &cases {
            let mut last = 0.0;
            for (i, mode) in [NoiseMode::Low, NoiseMode::Medium, NoiseMode::Strong]
                .into_iter()
                .enumerate()
            {
                let r = reduction_db(sig, mode);
                assert!(r < expect[i], "{name} {mode:?}: only {r:.1} dB");
                assert!(
                    r <= last + 0.5,
                    "{name}: {mode:?} weaker than previous mode"
                );
                last = r;
            }
        }
    }

    #[test]
    fn noise_suppression_keeps_speech_level() {
        use crate::testsig::*;
        let n = 48_000 * 4;
        let clean = speech(n, 120.0, 0.4);
        let noise = pink_noise(n, -48.0, 5);
        let noisy: Vec<f32> = clean.iter().zip(&noise).map(|(a, b)| a + b).collect();
        for mode in [NoiseMode::Low, NoiseMode::Medium, NoiseMode::Strong] {
            let mut c = DspChain::new(SR, 1024);
            let mut p = DspParams::default();
            p.voice_enabled = false;
            p.mic.noise.mode = mode;
            p.mic.compressor.enabled = false;
            p.mic.expander.enabled = false;
            p.mic.limiter.enabled = false;
            c.set_params(&p);
            let (l, _) = run(&mut c, &noisy);
            let change = rms_db(&l[96_000..]) - rms_db(&clean[96_000..]);
            assert!(
                change.abs() < 3.0,
                "{mode:?}: speech level changed {change:.1} dB"
            );
        }
    }

    #[test]
    fn latency_reflects_active_stages() {
        let mut c = DspChain::new(SR, 1024);
        let mut p = DspParams::default();
        p.mic.limiter.enabled = false;
        p.voice.pitch = PitchParams {
            enabled: true,
            semitones: -5.0,
            ..Default::default()
        };
        c.set_params(&p);
        run(&mut c, &vec![0.0; 4_800]);
        assert_eq!(
            c.latency(),
            crate::denoise::LATENCY + crate::wiener::LATENCY + 1024
        );
    }

    #[test]
    fn intensity_zero_means_effects_inaudible() {
        let x = voice_like(48_000);
        let mut a = DspChain::new(SR, 1024);
        let mut p = DspParams::default();
        p.voice = crate::presets::builtin("telephone").unwrap().voice;
        p.voice.intensity = 0.0;
        a.set_params(&p);
        let (l, _) = run(&mut a, &x);
        let mut b = DspChain::new(SR, 1024);
        let mut q = DspParams::default();
        q.voice = VoiceSettings::default();
        b.set_params(&q);
        let (m, _) = run(&mut b, &x);
        let diff: f32 = l[24_000..]
            .iter()
            .zip(&m[24_000..])
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(diff / 24_000.0 < 1e-3, "avg diff {}", diff / 24_000.0);
    }
}

#[cfg(test)]
mod noise_tuning {
    use super::*;
    use crate::testsig::*;

    fn reduce(noise: &[f32], mode: NoiseMode) -> f32 {
        let mut c = DspChain::new(SR, 1024);
        let mut p = DspParams::default();
        p.voice_enabled = false;
        p.mic.noise.mode = mode;
        p.mic.compressor.enabled = false;
        p.mic.expander.enabled = false;
        p.mic.limiter.enabled = false;
        c.set_params(&p);
        let mut l = vec![0.0; noise.len()];
        let mut r = vec![0.0; noise.len()];
        c.process(noise, &mut l, &mut r);
        let tail = noise.len() - 48_000;
        rms_db(&l[tail..]) - rms_db(&noise[tail..])
    }

    #[test]
    #[ignore = "prints a tuning table"]
    fn print_table() {
        let n = 48_000 * 4;
        for (name, sig) in [
            ("white", {
                let mut r = crate::util::Rng::new(42);
                (0..n)
                    .map(|_| (r.next_f32() * 2.0 - 1.0) * 0.03)
                    .collect::<Vec<f32>>()
            }),
            ("pink-45", pink_noise(n, -45.0, 1)),
            ("pink-35", pink_noise(n, -35.0, 7)),
            ("fan-40", fan_noise(n, -40.0, 3)),
            ("hum-40", hum(n, -40.0)),
            ("keys", keyboard(n, 0.2, 11)),
        ] {
            let row: Vec<String> = [NoiseMode::Low, NoiseMode::Medium, NoiseMode::Strong]
                .iter()
                .map(|&m| format!("{:?} {:.1}", m, reduce(&sig, m)))
                .collect();
            println!("{name:8} {}", row.join("  "));
        }
    }
}

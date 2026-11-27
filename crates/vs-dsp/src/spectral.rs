//! Spectral voice processor: pitch shifting with independent formant control, plus
//! "robot" (channel-vocoder with pulse-train excitation) and "whisper" modes.
//!
//! Pitch shifting uses the peak-locked phase-vocoder technique of Laroche & Dolson
//! ("New phase-vocoder techniques for pitch-shifting, harmonizing and other exotic effects",
//! WASPAA 1999): spectral peaks are detected, each peak's region of influence is moved as a whole
//! and receives a phase rotation that keeps it coherent from frame to frame. This preserves the
//! vertical phase relationships around partials and greatly reduces the "phasiness" of the
//! classic bin-by-bin phase vocoder.
//!
//! Formants are handled with a cepstrally smoothed spectral envelope: after the partials are moved
//! the spectrum is re-weighted so that the envelope ends up where the formant control says
//! (unchanged by default, which keeps pitch-shifted voices natural instead of "chipmunky").

use crate::util::Rng;
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::sync::Arc;

const TWO_PI: f32 = 2.0 * PI;
/// Overlap factor (hop = n / OVERLAP).
pub const OVERLAP: usize = 4;
/// Σ w² for a periodic Hann window at 75 % overlap.
const OLA_GAIN: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpectralMode {
    /// Pitch / formant shifting.
    #[default]
    Normal,
    /// Monotone robot: spectral envelope excited by a pulse train at `robot_pitch_hz`.
    Robot,
    /// Whisper: spectral envelope excited by noise (removes pitch entirely).
    Whisper,
}

#[inline]
fn wrap_phase(p: f32) -> f32 {
    let mut x = p + PI;
    x -= TWO_PI * (x / TWO_PI).floor();
    x - PI
}

pub struct SpectralVoice {
    sr: f32,
    n: usize,
    hop: usize,
    half: usize,
    latency: usize,
    fifo_offset: usize,
    r2c: Arc<dyn RealToComplex<f32>>,
    c2r: Arc<dyn ComplexToReal<f32>>,
    r2c_scratch: Vec<Complex<f32>>,
    c2r_scratch: Vec<Complex<f32>>,
    window: Vec<f32>,
    in_fifo: Vec<f32>,
    out_fifo: Vec<f32>,
    accum: Vec<f32>,
    rover: usize,
    time_buf: Vec<f32>,
    spec: Vec<Complex<f32>>,
    out_spec: Vec<Complex<f32>>,
    mag: Vec<f32>,
    phase: Vec<f32>,
    last_phase: Vec<f32>,
    rot: Vec<f32>,
    rot_prev: Vec<f32>,
    peaks: Vec<usize>,
    cep_spec: Vec<Complex<f32>>,
    cep_time: Vec<f32>,
    env_log: Vec<f32>,
    env_mag: Vec<f32>,
    lifter: usize,
    // Parameters.
    pitch: f32,
    formant: f32,
    mode: SpectralMode,
    robot_period: f64,
    next_pulse: f64,
    rng: Rng,
    // Bypass handling.
    active: bool,
    running: bool,
    warmup: usize,
    mix: f32,
    mix_step: f32,
}

impl SpectralVoice {
    /// `fft_size` must be a multiple of 4 (typical: 768 or 1024 at 48 kHz). All memory is allocated
    /// here; processing never allocates.
    pub fn new(sr: f32, fft_size: usize) -> Self {
        assert!(fft_size >= 256 && fft_size.is_multiple_of(OVERLAP));
        let n = fft_size;
        let hop = n / OVERLAP;
        let half = n / 2 + 1;
        let mut planner = RealFftPlanner::<f32>::new();
        let r2c = planner.plan_fft_forward(n);
        let c2r = planner.plan_fft_inverse(n);
        let r2c_scratch = r2c.make_scratch_vec();
        let c2r_scratch = c2r.make_scratch_vec();
        let window = (0..n)
            .map(|i| 0.5 - 0.5 * (TWO_PI * i as f32 / n as f32).cos())
            .collect();
        Self {
            sr,
            n,
            hop,
            half,
            latency: n,
            fifo_offset: n - hop,
            r2c,
            c2r,
            r2c_scratch,
            c2r_scratch,
            window,
            in_fifo: vec![0.0; n],
            out_fifo: vec![0.0; n],
            accum: vec![0.0; n],
            rover: n - hop,
            time_buf: vec![0.0; n],
            spec: vec![Complex::new(0.0, 0.0); half],
            out_spec: vec![Complex::new(0.0, 0.0); half],
            mag: vec![0.0; half],
            phase: vec![0.0; half],
            last_phase: vec![0.0; half],
            rot: vec![0.0; half],
            rot_prev: vec![0.0; half],
            peaks: Vec::with_capacity(half),
            cep_spec: vec![Complex::new(0.0, 0.0); half],
            cep_time: vec![0.0; n],
            env_log: vec![0.0; half],
            env_mag: vec![0.0; half],
            lifter: ((sr / 600.0).round() as usize).clamp(8, n / 4),
            pitch: 1.0,
            formant: 1.0,
            mode: SpectralMode::Normal,
            robot_period: (sr / 110.0) as f64,
            next_pulse: 0.0,
            rng: Rng::new(0x5eed),
            active: false,
            running: false,
            warmup: 0,
            mix: 0.0,
            mix_step: 1.0 / (0.015 * sr),
        }
    }

    pub fn fft_size(&self) -> usize {
        self.n
    }

    /// Algorithmic latency while running.
    pub fn latency(&self) -> usize {
        if self.running {
            self.latency
        } else {
            0
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Configure. `pitch_ratio`/`formant_ratio` are frequency ratios (1.0 = unchanged).
    pub fn configure(
        &mut self,
        pitch_ratio: f32,
        formant_ratio: f32,
        mode: SpectralMode,
        robot_pitch_hz: f32,
    ) {
        self.pitch = pitch_ratio.clamp(0.25, 4.0);
        self.formant = formant_ratio.clamp(0.25, 4.0);
        self.mode = mode;
        self.robot_period = (self.sr / robot_pitch_hz.clamp(30.0, 800.0)) as f64;
        let needed = mode != SpectralMode::Normal
            || (self.pitch - 1.0).abs() > 1e-4
            || (self.formant - 1.0).abs() > 1e-4;
        self.set_active(needed);
    }

    fn set_active(&mut self, active: bool) {
        if active && !self.running {
            self.clear();
            self.running = true;
            self.warmup = self.n;
            self.mix = 0.0;
        }
        self.active = active;
    }

    fn clear(&mut self) {
        self.in_fifo.fill(0.0);
        self.out_fifo.fill(0.0);
        self.accum.fill(0.0);
        self.last_phase.fill(0.0);
        self.rot.fill(0.0);
        self.rot_prev.fill(0.0);
        self.rover = self.fifo_offset;
        self.next_pulse = 0.0;
    }

    /// Process one sample (streaming, fixed latency of `n` samples while active).
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if !self.running {
            return x;
        }
        self.in_fifo[self.rover] = x;
        let y = self.out_fifo[self.rover - self.fifo_offset];
        self.rover += 1;
        if self.rover >= self.n {
            self.rover = self.fifo_offset;
            self.process_frame();
            let hop = self.hop;
            self.out_fifo[..hop].copy_from_slice(&self.accum[..hop]);
            self.accum.copy_within(hop.., 0);
            let n = self.n;
            self.accum[n - hop..].fill(0.0);
            self.in_fifo.copy_within(hop.., 0);
        }
        // Crossfade between dry and processed when (de)activating.
        if self.warmup > 0 {
            self.warmup -= 1;
        } else if self.active {
            self.mix = (self.mix + self.mix_step).min(1.0);
        } else {
            self.mix = (self.mix - self.mix_step).max(0.0);
            if self.mix == 0.0 {
                self.running = false;
            }
        }
        x + (y - x) * self.mix
    }

    fn process_frame(&mut self) {
        let n = self.n;
        let half = self.half;
        for i in 0..n {
            self.time_buf[i] = self.in_fifo[i] * self.window[i];
        }
        if self
            .r2c
            .process_with_scratch(&mut self.time_buf, &mut self.spec, &mut self.r2c_scratch)
            .is_err()
        {
            return;
        }
        let mut energy = 0.0f32;
        for k in 0..half {
            let c = self.spec[k];
            self.mag[k] = c.norm();
            self.phase[k] = c.im.atan2(c.re);
            energy += self.mag[k] * self.mag[k];
        }

        match self.mode {
            SpectralMode::Normal => self.shift_frame(),
            SpectralMode::Robot => {
                self.compute_envelope();
                self.robot_frame(energy);
            }
            SpectralMode::Whisper => {
                self.compute_envelope();
                self.whisper_frame(energy);
            }
        }
        self.last_phase.copy_from_slice(&self.phase);

        self.out_spec[0].im = 0.0;
        self.out_spec[half - 1].im = 0.0;
        if self
            .c2r
            .process_with_scratch(
                &mut self.out_spec,
                &mut self.time_buf,
                &mut self.c2r_scratch,
            )
            .is_err()
        {
            return;
        }
        let norm = 1.0 / (n as f32 * OLA_GAIN);
        for i in 0..n {
            let v = self.time_buf[i] * self.window[i] * norm;
            self.accum[i] += if v.is_finite() { v } else { 0.0 };
        }
    }

    /// Cepstrally smoothed log-magnitude envelope of the current analysis spectrum.
    fn compute_envelope(&mut self) {
        let n = self.n;
        let half = self.half;
        for k in 0..half {
            self.cep_spec[k] = Complex::new((self.mag[k] + 1.0e-6).ln(), 0.0);
        }
        if self
            .c2r
            .process_with_scratch(
                &mut self.cep_spec,
                &mut self.cep_time,
                &mut self.c2r_scratch,
            )
            .is_err()
        {
            self.env_log.fill(0.0);
            return;
        }
        let l = self.lifter;
        let inv_n = 1.0 / n as f32;
        for (q, c) in self.cep_time.iter_mut().enumerate() {
            let keep = q < l || q > n - l;
            *c = if keep { *c * inv_n } else { 0.0 };
        }
        if self
            .r2c
            .process_with_scratch(
                &mut self.cep_time,
                &mut self.cep_spec,
                &mut self.r2c_scratch,
            )
            .is_err()
        {
            self.env_log.fill(0.0);
            return;
        }
        for k in 0..half {
            self.env_log[k] = self.cep_spec[k].re;
        }
    }

    #[inline]
    fn env_at(&self, bin: f32) -> f32 {
        let max = (self.half - 1) as f32;
        let b = bin.clamp(0.0, max);
        let i = b as usize;
        if i + 1 >= self.half {
            return self.env_log[self.half - 1];
        }
        let f = b - i as f32;
        self.env_log[i] * (1.0 - f) + self.env_log[i + 1] * f
    }

    fn shift_frame(&mut self) {
        let half = self.half;
        let hop = self.hop as f32;
        let n = self.n as f32;
        let expected = TWO_PI * hop / n;
        self.out_spec.fill(Complex::new(0.0, 0.0));
        self.rot.fill(0.0);

        // Peak picking.
        let max_mag = self.mag.iter().cloned().fold(0.0f32, f32::max);
        if max_mag < 1.0e-9 {
            std::mem::swap(&mut self.rot, &mut self.rot_prev);
            return;
        }
        let thr = (max_mag * 1.0e-4).max(1.0e-9);
        self.peaks.clear();
        for k in 1..half - 1 {
            let m = self.mag[k];
            // ±1-bin local maxima: low voices (≈100 Hz) have harmonics only ~2 bins apart at
            // 1024 points, so a wider neighbourhood would miss most of them.
            if m > thr && m >= self.mag[k - 1] && m > self.mag[k + 1] {
                self.peaks.push(k);
            }
        }
        if self.peaks.is_empty() {
            std::mem::swap(&mut self.rot, &mut self.rot_prev);
            return;
        }

        let use_env = (self.formant - 1.0).abs() > 1e-4 || (self.pitch - 1.0).abs() > 1e-4;
        if use_env {
            self.compute_envelope();
        }
        let inv_formant = 1.0 / self.formant;
        let bin_per_rad = n / TWO_PI;

        let mut start = 0usize;
        let npeaks = self.peaks.len();
        for pi in 0..npeaks {
            let p = self.peaks[pi];
            let end = if pi + 1 < npeaks {
                // Region boundary: the lowest bin between this peak and the next one.
                let next = self.peaks[pi + 1];
                let mut v = p + 1;
                for k in p + 1..next {
                    if self.mag[k] < self.mag[v] {
                        v = k;
                    }
                }
                v.min(next - 1)
            } else {
                half - 1
            };

            // True (instantaneous) frequency of the peak from the phase advance.
            let dphi = wrap_phase(self.phase[p] - self.last_phase[p] - p as f32 * expected);
            let omega = (p as f32 * expected + dphi) / hop; // rad / sample
            let omega_new = omega * self.pitch;
            let shift = ((omega_new - omega) * bin_per_rad).round() as isize;
            let theta = wrap_phase(self.rot_prev[p] + (omega_new - omega) * hop);
            let (s, c) = theta.sin_cos();
            let rotation = Complex::new(c, s);

            for k in start..=end {
                self.rot[k] = theta;
                let j = k as isize + shift;
                if j < 0 || j as usize >= half {
                    continue;
                }
                let j = j as usize;
                let gain = if use_env {
                    (self.env_at(j as f32 * inv_formant) - self.env_log[k])
                        .clamp(-3.0, 3.0)
                        .exp()
                } else {
                    1.0
                };
                self.out_spec[j] += self.spec[k] * rotation * gain;
            }
            start = end + 1;
        }
        std::mem::swap(&mut self.rot, &mut self.rot_prev);
    }

    /// Scale `out_spec` so its energy matches the analysis energy.
    fn match_energy(&mut self, energy: f32) {
        let out_e: f32 = self.out_spec.iter().map(|c| c.norm_sqr()).sum();
        if out_e > 1.0e-12 {
            let g = (energy / out_e).sqrt().min(100.0);
            for c in self.out_spec.iter_mut() {
                *c *= g;
            }
        }
    }

    fn robot_frame(&mut self, energy: f32) {
        let half = self.half;
        let n = self.n as f64;
        self.out_spec.fill(Complex::new(0.0, 0.0));
        // Envelope magnitudes, optionally warped by the formant ratio.
        let inv_formant = 1.0 / self.formant;
        for k in 0..half {
            self.env_mag[k] = self.env_at(k as f32 * inv_formant).exp();
        }
        let mut p = self.next_pulse;
        while p < n {
            // Each pulse at local time p contributes E(k) * e^{-i 2π k p / n}.
            let step = -2.0 * std::f64::consts::PI * p / n;
            let (s, c) = step.sin_cos();
            let rot = Complex::new(c, s);
            let mut ph = Complex::new(1.0f64, 0.0);
            for k in 0..half {
                let e = self.env_mag[k];
                self.out_spec[k] += Complex::new(ph.re as f32, ph.im as f32) * e;
                ph *= rot;
            }
            p += self.robot_period;
        }
        // Next frame starts `hop` samples later.
        let mut next = self.next_pulse - self.hop as f64;
        while next < 0.0 {
            next += self.robot_period;
        }
        self.next_pulse = next;
        self.match_energy(energy);
    }

    fn whisper_frame(&mut self, energy: f32) {
        let half = self.half;
        let inv_formant = 1.0 / self.formant;
        for k in 0..half {
            let e = self.env_at(k as f32 * inv_formant).exp();
            let ph = self.rng.next_f32() * TWO_PI;
            let (s, c) = ph.sin_cos();
            self.out_spec[k] = Complex::new(c * e, s * e);
        }
        self.match_energy(energy * 0.8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Harmonic-rich test tone (sawtooth-like, band-limited).
    fn harmonic(f0: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / SR;
                (1..=12)
                    .map(|h| (TWO_PI * f0 * h as f32 * t).sin() / h as f32)
                    .sum::<f32>()
                    * 0.2
            })
            .collect()
    }

    /// Fundamental estimate by normalised autocorrelation.
    fn estimate_f0(x: &[f32]) -> f32 {
        let min_lag = (SR / 1_000.0) as usize;
        let max_lag = (SR / 50.0) as usize;
        let r: Vec<f32> = (0..max_lag)
            .map(|lag| {
                if lag < min_lag {
                    return 0.0;
                }
                let (mut acc, mut e1, mut e2) = (0.0, 0.0, 0.0);
                for i in 0..x.len() - max_lag {
                    acc += x[i] * x[i + lag];
                    e1 += x[i] * x[i];
                    e2 += x[i + lag] * x[i + lag];
                }
                acc / (e1 * e2).sqrt().max(1e-9)
            })
            .collect();
        let max = r.iter().cloned().fold(f32::MIN, f32::max);
        // First local maximum close to the global maximum (avoids octave errors).
        let lag = (min_lag + 1..max_lag - 1)
            .find(|&l| r[l] >= 0.9 * max && r[l] >= r[l - 1] && r[l] >= r[l + 1])
            .unwrap_or(min_lag);
        SR / lag as f32
    }

    fn spectral_centroid(x: &[f32]) -> f32 {
        let n = 4096;
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let mut acc_num = 0.0;
        let mut acc_den = 0.0;
        for chunk in x.chunks_exact(n) {
            let mut buf: Vec<f32> = chunk
                .iter()
                .enumerate()
                .map(|(i, v)| v * (0.5 - 0.5 * (TWO_PI * i as f32 / n as f32).cos()))
                .collect();
            let mut out = fft.make_output_vec();
            fft.process(&mut buf, &mut out).unwrap();
            for (k, c) in out.iter().enumerate() {
                let f = k as f32 * SR / n as f32;
                acc_num += f * c.norm();
                acc_den += c.norm();
            }
        }
        acc_num / acc_den
    }

    fn run(sv: &mut SpectralVoice, x: &[f32]) -> Vec<f32> {
        x.iter().map(|&v| sv.process(v)).collect()
    }

    #[test]
    fn reported_latency_matches_measured_delay() {
        // Formant ratio barely off 1.0 keeps the stage active while leaving the signal ~intact.
        let x = harmonic(220.0, 24_000);
        let mut sv = SpectralVoice::new(SR, 1024);
        sv.configure(1.0, 1.0001, SpectralMode::Normal, 110.0);
        let y = run(&mut sv, &x);
        let lat = sv.latency() as i64;
        let mut best = (0i64, f32::MIN);
        for d in lat - 64..lat + 64 {
            let c: f32 = (8_000..20_000)
                .map(|i| y[i] * x[(i as i64 - d) as usize])
                .sum();
            if c > best.1 {
                best = (d, c);
            }
        }
        assert_eq!(best.0, lat);
    }

    #[test]
    fn identity_settings_are_bypassed() {
        let mut sv = SpectralVoice::new(SR, 1024);
        sv.configure(1.0, 1.0, SpectralMode::Normal, 110.0);
        assert!(!sv.is_running());
        assert_eq!(sv.process(0.3), 0.3);
    }

    fn tone_level(x: &[f32], freq: f32) -> f32 {
        let w = TWO_PI * freq / SR;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, v) in x.iter().enumerate() {
            re += v * (w * i as f32).cos();
            im += v * (w * i as f32).sin();
        }
        (re * re + im * im).sqrt() / x.len() as f32
    }

    #[test]
    fn octave_up_doubles_f0() {
        let x = harmonic(150.0, 48_000);
        let mut sv = SpectralVoice::new(SR, 1024);
        sv.configure(2.0, 1.0, SpectralMode::Normal, 110.0);
        let y = run(&mut sv, &x);
        let f0 = estimate_f0(&y[24_000..40_000]);
        assert!((f0 - 300.0).abs() < 8.0, "f0 {f0}");
        // The original fundamental must be gone, not just masked.
        let seg = &y[24_000..40_000];
        assert!(tone_level(seg, 150.0) < tone_level(seg, 300.0) * 0.1);
    }

    #[test]
    fn shifting_down_lowers_f0_accurately() {
        for st in [-4.0f32, -7.0, 5.0] {
            let x = harmonic(200.0, 48_000);
            let ratio = 2f32.powf(st / 12.0);
            let mut sv = SpectralVoice::new(SR, 1024);
            sv.configure(ratio, 1.0, SpectralMode::Normal, 110.0);
            let y = run(&mut sv, &x);
            let f0 = estimate_f0(&y[24_000..40_000]);
            let expected = 200.0 * ratio;
            assert!(
                (f0 - expected).abs() / expected < 0.03,
                "st {st}: f0 {f0}, expected {expected}"
            );
        }
    }

    #[test]
    fn level_is_preserved_reasonably() {
        let x = harmonic(180.0, 48_000);
        let mut sv = SpectralVoice::new(SR, 1024);
        sv.configure(0.8, 1.0, SpectralMode::Normal, 110.0);
        let y = run(&mut sv, &x);
        let rx = (x[24_000..].iter().map(|v| v * v).sum::<f32>()).sqrt();
        let ry = (y[24_000..].iter().map(|v| v * v).sum::<f32>()).sqrt();
        let db = 20.0 * (ry / rx).log10();
        assert!(db.abs() < 3.0, "level change {db} dB");
    }

    #[test]
    fn formant_shift_moves_spectral_centroid() {
        let x = harmonic(160.0, 96_000);
        let mut up = SpectralVoice::new(SR, 1024);
        up.configure(1.0, 1.4, SpectralMode::Normal, 110.0);
        let mut down = SpectralVoice::new(SR, 1024);
        down.configure(1.0, 0.7, SpectralMode::Normal, 110.0);
        let yu = run(&mut up, &x);
        let yd = run(&mut down, &x);
        let cx = spectral_centroid(&x[48_000..]);
        let cu = spectral_centroid(&yu[48_000..]);
        let cd = spectral_centroid(&yd[48_000..]);
        assert!(cu > cx * 1.1, "up {cu} vs {cx}");
        assert!(cd < cx * 0.9, "down {cd} vs {cx}");
        // Pitch must stay where it was.
        let f0 = estimate_f0(&yu[48_000..64_000]);
        assert!((f0 - 160.0).abs() < 6.0, "f0 {f0}");
    }

    #[test]
    fn robot_mode_imposes_requested_pitch() {
        let x = harmonic(230.0, 48_000);
        let mut sv = SpectralVoice::new(SR, 1024);
        sv.configure(1.0, 1.0, SpectralMode::Robot, 120.0);
        let y = run(&mut sv, &x);
        let f0 = estimate_f0(&y[24_000..40_000]);
        assert!((f0 - 120.0).abs() < 5.0, "f0 {f0}");
    }

    #[test]
    fn whisper_mode_is_finite_and_audible() {
        let x = harmonic(200.0, 48_000);
        let mut sv = SpectralVoice::new(SR, 768);
        sv.configure(1.0, 1.0, SpectralMode::Whisper, 110.0);
        let y = run(&mut sv, &x);
        assert!(y.iter().all(|v| v.is_finite()));
        let e: f32 = y[24_000..].iter().map(|v| v * v).sum();
        assert!(e > 1.0);
    }

    #[test]
    fn deactivation_returns_to_dry() {
        let x = harmonic(200.0, 24_000);
        let mut sv = SpectralVoice::new(SR, 1024);
        sv.configure(1.5, 1.0, SpectralMode::Normal, 110.0);
        run(&mut sv, &x);
        sv.configure(1.0, 1.0, SpectralMode::Normal, 110.0);
        run(&mut sv, &x);
        assert!(!sv.is_running());
        assert_eq!(sv.latency(), 0);
    }
}

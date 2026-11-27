//! Stationary-noise post filter (STFT Wiener filter with minimum-statistics noise tracking).
//!
//! RNNoise is excellent on non-stationary noise but can leave a broadband residual when the noise
//! spectrum resembles speech (pink-ish room/PC noise). This stage tracks the noise floor per
//! frequency bin (it follows the running minimum of the smoothed power, rising slowly) and applies a
//! decision-directed Wiener gain (Ephraim & Malah) with a configurable floor so speech is not
//! over-suppressed and "musical noise" stays low.
//!
//! STFT: 512-point, 50 % overlap, √Hann analysis/synthesis (perfect reconstruction), 10.7 ms latency.

use crate::util::db_to_lin;
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

const N: usize = 512;
const HOP: usize = N / 2;
const HALF: usize = N / 2 + 1;
/// Offset of the write position inside the input FIFO.
const FIFO_OFFSET: usize = N - HOP;
/// Latency while active (one full frame).
pub const LATENCY: usize = N;

pub struct WienerDenoiser {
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
    smooth: Vec<f32>,
    noise: Vec<f32>,
    prev_gain: Vec<f32>,
    prev_gamma: Vec<f32>,
    gain: Vec<f32>,
    frames: u32,
    floor: f32,
    rise: f32,
    // Bypass handling.
    active: bool,
    running: bool,
    warmup: usize,
    mix: f32,
    mix_step: f32,
}

impl WienerDenoiser {
    pub fn new(sr: f32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let r2c = planner.plan_fft_forward(N);
        let c2r = planner.plan_fft_inverse(N);
        let window = (0..N)
            .map(|i| (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).sqrt())
            .collect();
        // Noise floor may rise by ~3 dB per 1.5 s.
        let frames_per_sec = sr / HOP as f32;
        let rise = 2f32.powf(1.0 / (1.5 * frames_per_sec));
        Self {
            r2c_scratch: r2c.make_scratch_vec(),
            c2r_scratch: c2r.make_scratch_vec(),
            r2c,
            c2r,
            window,
            in_fifo: vec![0.0; N],
            out_fifo: vec![0.0; N],
            accum: vec![0.0; N],
            rover: FIFO_OFFSET,
            time_buf: vec![0.0; N],
            spec: vec![Complex::new(0.0, 0.0); HALF],
            smooth: vec![0.0; HALF],
            noise: vec![0.0; HALF],
            prev_gain: vec![1.0; HALF],
            prev_gamma: vec![1.0; HALF],
            gain: vec![1.0; HALF],
            frames: 0,
            floor: db_to_lin(-15.0),
            rise,
            active: false,
            running: false,
            warmup: 0,
            mix: 0.0,
            mix_step: 1.0 / (0.015 * sr),
        }
    }

    /// `floor_db`: maximum attenuation per bin (e.g. -12 = gentle, -25 = aggressive).
    pub fn configure(&mut self, enabled: bool, floor_db: f32) {
        self.floor = db_to_lin(floor_db.clamp(-40.0, 0.0));
        if enabled && !self.running {
            self.in_fifo.fill(0.0);
            self.out_fifo.fill(0.0);
            self.accum.fill(0.0);
            self.rover = FIFO_OFFSET;
            self.prev_gain.fill(1.0);
            self.prev_gamma.fill(1.0);
            self.frames = 0;
            self.running = true;
            self.warmup = N;
            self.mix = 0.0;
        }
        self.active = enabled;
    }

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

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if !self.running {
            return x;
        }
        self.in_fifo[self.rover] = x;
        let y = self.out_fifo[self.rover - FIFO_OFFSET];
        self.rover += 1;
        if self.rover >= N {
            self.rover = FIFO_OFFSET;
            self.process_frame();
            self.out_fifo[..HOP].copy_from_slice(&self.accum[..HOP]);
            self.accum.copy_within(HOP.., 0);
            self.accum[N - HOP..].fill(0.0);
            self.in_fifo.copy_within(HOP.., 0);
        }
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
        for i in 0..N {
            self.time_buf[i] = self.in_fifo[i] * self.window[i];
        }
        if self
            .r2c
            .process_with_scratch(&mut self.time_buf, &mut self.spec, &mut self.r2c_scratch)
            .is_err()
        {
            return;
        }
        let init = self.frames < 8;
        for k in 0..HALF {
            let p = self.spec[k].norm_sqr();
            if self.frames == 0 {
                self.smooth[k] = p;
                self.noise[k] = p;
            }
            self.smooth[k] = 0.8 * self.smooth[k] + 0.2 * p;
            if init {
                self.noise[k] = 0.7 * self.noise[k] + 0.3 * self.smooth[k];
            } else if self.smooth[k] < self.noise[k] {
                self.noise[k] = 0.85 * self.noise[k] + 0.15 * self.smooth[k];
            } else {
                self.noise[k] *= self.rise;
            }
            // The tracked minimum under-estimates the mean noise power; compensate.
            let nk = (self.noise[k] * 1.8).max(1.0e-14);
            let gamma = (p / nk).min(1.0e4);
            let xi = 0.98 * self.prev_gain[k] * self.prev_gain[k] * self.prev_gamma[k]
                + 0.02 * (gamma - 1.0).max(0.0);
            let g = (xi / (1.0 + xi)).max(self.floor);
            self.gain[k] = g;
            self.prev_gamma[k] = gamma;
        }
        self.frames = self.frames.saturating_add(1);
        // Light smoothing across frequency reduces musical noise.
        let mut prev = self.gain[0];
        for k in 0..HALF {
            let next = if k + 1 < HALF {
                self.gain[k + 1]
            } else {
                self.gain[k]
            };
            let g = 0.25 * prev + 0.5 * self.gain[k] + 0.25 * next;
            prev = self.gain[k];
            self.prev_gain[k] = g;
            self.spec[k] *= g;
        }
        self.spec[0].im = 0.0;
        self.spec[HALF - 1].im = 0.0;
        if self
            .c2r
            .process_with_scratch(&mut self.spec, &mut self.time_buf, &mut self.c2r_scratch)
            .is_err()
        {
            return;
        }
        let norm = 1.0 / N as f32;
        for i in 0..N {
            let v = self.time_buf[i] * self.window[i] * norm;
            self.accum[i] += if v.is_finite() { v } else { 0.0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig::*;

    #[test]
    fn perfect_reconstruction_with_unity_floor() {
        // With a 0 dB floor every gain is 1, so analysis/synthesis must reconstruct exactly.
        let mut w = WienerDenoiser::new(SR);
        w.configure(true, 0.0);
        let x: Vec<f32> = (0..48_000)
            .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / SR).sin())
            .collect();
        let y: Vec<f32> = x.iter().map(|&v| w.process(v)).collect();
        let err: f32 = (24_000..48_000)
            .map(|i| (y[i] - x[i - LATENCY]).powi(2))
            .sum::<f32>()
            / 24_000.0;
        assert!(err.sqrt() < 1e-4, "rms error {}", err.sqrt());
    }

    #[test]
    fn removes_steady_tones_like_hum() {
        // A perfectly stationary tone is indistinguishable from hum and must be attenuated.
        let mut w = WienerDenoiser::new(SR);
        w.configure(true, -20.0);
        let x: Vec<f32> = (0..96_000)
            .map(|i| 0.05 * (2.0 * std::f32::consts::PI * 100.0 * i as f32 / SR).sin())
            .collect();
        let y: Vec<f32> = x.iter().map(|&v| w.process(v)).collect();
        assert!(rms_db(&y[48_000..]) - rms_db(&x[48_000..]) < -12.0);
    }

    #[test]
    fn suppresses_stationary_pink_noise() {
        let noise = pink_noise(48_000 * 4, -40.0, 3);
        let mut w = WienerDenoiser::new(SR);
        w.configure(true, -20.0);
        let y: Vec<f32> = noise.iter().map(|&v| w.process(v)).collect();
        let red = rms_db(&y[96_000..]) - rms_db(&noise[96_000..]);
        assert!(red < -12.0, "reduction {red}");
    }

    #[test]
    fn preserves_speech_over_noise() {
        let n = 48_000 * 4;
        let speech = speech(n, 130.0, 0.4);
        let noise = pink_noise(n, -45.0, 9);
        let mix: Vec<f32> = speech.iter().zip(&noise).map(|(a, b)| a + b).collect();
        let mut w = WienerDenoiser::new(SR);
        w.configure(true, -20.0);
        let y: Vec<f32> = mix.iter().map(|&v| w.process(v)).collect();
        let level_change = rms_db(&y[96_000..]) - rms_db(&speech[96_000 - LATENCY..n - LATENCY]);
        assert!(
            level_change.abs() < 2.0,
            "speech level changed by {level_change} dB"
        );
    }
}

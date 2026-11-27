//! RBJ "Audio EQ Cookbook" biquad filters (transposed direct form II).

use crate::util::flush;
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    Peak,
    LowShelf,
    HighShelf,
    AllPass,
}

/// Normalised biquad coefficients (a0 == 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Default for Coeffs {
    fn default() -> Self {
        Self::identity()
    }
}

impl Coeffs {
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    /// Design a filter. `freq` is clamped to a safe range below Nyquist, `q` must be > 0.
    pub fn new(kind: FilterKind, sample_rate: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        let freq = freq.clamp(10.0, sample_rate * 0.49);
        let q = q.max(0.05);
        let w0 = 2.0 * PI * freq / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let a = 10f32.powf(gain_db / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterKind::LowPass => {
                let b1 = 1.0 - cos_w0;
                (
                    b1 * 0.5,
                    b1,
                    b1 * 0.5,
                    1.0 + alpha,
                    -2.0 * cos_w0,
                    1.0 - alpha,
                )
            }
            FilterKind::HighPass => {
                let b1 = -(1.0 + cos_w0);
                (
                    (1.0 + cos_w0) * 0.5,
                    b1,
                    (1.0 + cos_w0) * 0.5,
                    1.0 + alpha,
                    -2.0 * cos_w0,
                    1.0 - alpha,
                )
            }
            FilterKind::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha),
            FilterKind::Notch => (
                1.0,
                -2.0 * cos_w0,
                1.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterKind::AllPass => (
                1.0 - alpha,
                -2.0 * cos_w0,
                1.0 + alpha,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterKind::Peak => (
                1.0 + alpha * a,
                -2.0 * cos_w0,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos_w0,
                1.0 - alpha / a,
            ),
            FilterKind::LowShelf => {
                let sq = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 + sq),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 - sq),
                    (a + 1.0) + (a - 1.0) * cos_w0 + sq,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                    (a + 1.0) + (a - 1.0) * cos_w0 - sq,
                )
            }
            FilterKind::HighShelf => {
                let sq = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 + sq),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 - sq),
                    (a + 1.0) - (a - 1.0) * cos_w0 + sq,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                    (a + 1.0) - (a - 1.0) * cos_w0 - sq,
                )
            }
        };
        let inv = 1.0 / a0;
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
        }
    }

    /// Magnitude response at `freq` (linear). Useful for tests and UI curves.
    pub fn magnitude_at(&self, freq: f32, sample_rate: f32) -> f32 {
        let w = 2.0 * std::f64::consts::PI * freq as f64 / sample_rate as f64;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let (b0, b1, b2) = (self.b0 as f64, self.b1 as f64, self.b2 as f64);
        let (a1, a2) = (self.a1 as f64, self.a2 as f64);
        let num_re = b0 + b1 * c1 + b2 * c2;
        let num_im = -(b1 * s1 + b2 * s2);
        let den_re = 1.0 + a1 * c1 + a2 * c2;
        let den_im = -(a1 * s1 + a2 * s2);
        let num = (num_re * num_re + num_im * num_im).sqrt();
        let den = (den_re * den_re + den_im * den_im).sqrt();
        (num / den) as f32
    }
}

/// A single biquad section with its state.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    c: Coeffs,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn new(c: Coeffs) -> Self {
        Self {
            c,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn design(kind: FilterKind, sample_rate: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        Self::new(Coeffs::new(kind, sample_rate, freq, q, gain_db))
    }

    #[inline]
    pub fn set(&mut self, c: Coeffs) {
        self.c = c;
    }

    #[inline]
    pub fn coeffs(&self) -> Coeffs {
        self.c
    }

    #[inline]
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let c = &self.c;
        let y = c.b0 * x + self.z1;
        self.z1 = flush(c.b1 * x - c.a1 * y + self.z2);
        self.z2 = flush(c.b2 * x - c.a2 * y);
        y
    }
}

/// Simple one-pole low-pass (6 dB/oct), handy for damping inside feedback loops.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnePole {
    a: f32,
    z: f32,
}

impl OnePole {
    pub fn lowpass(freq: f32, sample_rate: f32) -> Self {
        let mut s = Self::default();
        s.set_lowpass(freq, sample_rate);
        s
    }

    pub fn set_lowpass(&mut self, freq: f32, sample_rate: f32) {
        let freq = freq.clamp(10.0, sample_rate * 0.49);
        self.a = (-2.0 * PI * freq / sample_rate).exp();
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.z = flush(x + (self.z - x) * self.a);
        self.z
    }

    pub fn reset(&mut self) {
        self.z = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn measure(mut f: Biquad, freq: f32) -> f32 {
        // Drive a sine through the filter and measure output RMS after settling.
        let n = 48_000;
        let mut acc = 0.0f64;
        let mut cnt = 0;
        for i in 0..n {
            let x = (2.0 * PI * freq * i as f32 / SR).sin();
            let y = f.process(x);
            if i > n / 2 {
                acc += (y * y) as f64;
                cnt += 1;
            }
        }
        ((acc / cnt as f64).sqrt() * std::f64::consts::SQRT_2) as f32
    }

    #[test]
    fn highpass_blocks_low_frequencies() {
        let f = Biquad::design(FilterKind::HighPass, SR, 100.0, 0.707, 0.0);
        assert!(measure(f, 20.0) < 0.06);
        assert!((measure(f, 2_000.0) - 1.0).abs() < 0.02);
    }

    #[test]
    fn lowpass_blocks_high_frequencies() {
        let f = Biquad::design(FilterKind::LowPass, SR, 1_000.0, 0.707, 0.0);
        assert!(measure(f, 10_000.0) < 0.02);
        assert!((measure(f, 100.0) - 1.0).abs() < 0.02);
    }

    #[test]
    fn peak_gain_matches_design() {
        let c = Coeffs::new(FilterKind::Peak, SR, 1_000.0, 1.0, 6.0);
        let db = 20.0 * c.magnitude_at(1_000.0, SR).log10();
        assert!((db - 6.0).abs() < 0.05, "got {db}");
        let far = 20.0 * c.magnitude_at(20.0, SR).log10();
        assert!(far.abs() < 0.2);
    }

    #[test]
    fn shelves_match_design() {
        let ls = Coeffs::new(FilterKind::LowShelf, SR, 200.0, 0.707, 9.0);
        assert!((20.0 * ls.magnitude_at(20.0, SR).log10() - 9.0).abs() < 0.3);
        let hs = Coeffs::new(FilterKind::HighShelf, SR, 5_000.0, 0.707, -6.0);
        assert!((20.0 * hs.magnitude_at(20_000.0, SR).log10() + 6.0).abs() < 0.3);
    }

    #[test]
    fn measured_response_matches_analytic() {
        let c = Coeffs::new(FilterKind::BandPass, SR, 1_500.0, 2.0, 0.0);
        let analytic = c.magnitude_at(3_000.0, SR);
        let measured = measure(Biquad::new(c), 3_000.0);
        assert!((analytic - measured).abs() < 0.01);
    }
}

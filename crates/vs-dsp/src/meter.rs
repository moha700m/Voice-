//! Level metering and visualisation helpers.

use realfft::{num_complex::Complex, RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// Peak absolute value of a block.
#[inline]
pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

/// RMS of a block.
#[inline]
pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

/// Ballistic meter value: instant attack, exponential release (per update call).
#[derive(Debug, Clone, Copy, Default)]
pub struct Ballistic {
    value: f32,
}

impl Ballistic {
    /// `release` is the multiplicative decay per update (e.g. 0.85 at 30 Hz).
    pub fn update(&mut self, input: f32, release: f32) -> f32 {
        self.value = if input > self.value {
            input
        } else {
            input.max(self.value * release)
        };
        self.value
    }
}

/// Log-spaced spectrum analyser for UI visualisation. Not used on the audio thread.
pub struct SpectrumAnalyzer {
    n: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    bands: Vec<(usize, usize)>,
}

impl SpectrumAnalyzer {
    pub fn new(n: usize, num_bands: usize, sample_rate: f32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let window = (0..n)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())
            .collect();
        let half = n / 2;
        let (fmin, fmax) = (60.0f32, (sample_rate * 0.45).min(16_000.0));
        let bin = |f: f32| ((f / sample_rate * n as f32) as usize).clamp(1, half);
        let bands = (0..num_bands)
            .map(|b| {
                let f0 = fmin * (fmax / fmin).powf(b as f32 / num_bands as f32);
                let f1 = fmin * (fmax / fmin).powf((b + 1) as f32 / num_bands as f32);
                let lo = bin(f0);
                let hi = bin(f1).max(lo + 1).min(half);
                (lo, hi)
            })
            .collect();
        Self {
            n,
            output: fft.make_output_vec(),
            fft,
            window,
            input: vec![0.0; n],
            bands,
        }
    }

    pub fn size(&self) -> usize {
        self.n
    }

    /// Analyse the most recent `n` samples; writes normalised 0..1 band levels into `out`.
    pub fn analyze(&mut self, samples: &[f32], out: &mut [f32]) {
        let n = self.n;
        let take = samples.len().min(n);
        self.input.fill(0.0);
        let src = &samples[samples.len() - take..];
        let dst = &mut self.input[n - take..];
        for ((d, &s), &w) in dst.iter_mut().zip(src).zip(&self.window[n - take..]) {
            *d = s * w;
        }
        if self.fft.process(&mut self.input, &mut self.output).is_err() {
            out.fill(0.0);
            return;
        }
        let norm = 2.0 / (n as f32 * 0.5);
        for (o, &(lo, hi)) in out.iter_mut().zip(&self.bands) {
            let mut m = 0.0f32;
            for c in &self.output[lo..hi] {
                m = m.max(c.norm());
            }
            let db = 20.0 * (m * norm).max(1e-9).log10();
            // Map -84 dB .. 0 dB to 0..1.
            *o = ((db + 84.0) / 84.0).clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rms_and_peak_of_sine() {
        let x: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * std::f32::consts::PI * 1_000.0 * i as f32 / 48_000.0).sin())
            .collect();
        assert!((rms(&x) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
        assert!((peak(&x) - 1.0).abs() < 1e-3);
        assert_eq!(rms(&[]), 0.0);
    }

    #[test]
    fn ballistics_attack_instantly_release_slowly() {
        let mut b = Ballistic::default();
        assert_eq!(b.update(0.8, 0.5), 0.8);
        assert_eq!(b.update(0.0, 0.5), 0.4);
        assert_eq!(b.update(0.9, 0.5), 0.9);
    }

    #[test]
    fn spectrum_peaks_in_the_right_band() {
        let sr = 48_000.0;
        let mut a = SpectrumAnalyzer::new(2048, 24, sr);
        let x: Vec<f32> = (0..2048)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 1_000.0 * i as f32 / sr).sin())
            .collect();
        let mut bands = vec![0.0; 24];
        a.analyze(&x, &mut bands);
        let max_band = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0;
        // 1 kHz on a 60 Hz..16 kHz log scale with 24 bands.
        let expected = ((1_000.0f32 / 60.0).ln() / (16_000.0f32 / 60.0).ln() * 24.0) as usize;
        assert!((max_band as i32 - expected as i32).abs() <= 1);
        assert!(bands[max_band] > 0.8);
    }
}

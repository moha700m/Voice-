//! Deterministic test signals approximating real-world microphone conditions. Used by unit tests
//! and the offline benchmark example; not used at runtime.

use crate::biquad::{Biquad, FilterKind};
use crate::util::Rng;
use std::f32::consts::PI;

pub const SR: f32 = 48_000.0;

/// Pink-ish noise (Paul Kellet's economy filter) scaled to the given RMS in dBFS.
pub fn pink_noise(n: usize, rms_db: f32, seed: u32) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let (mut b0, mut b1, mut b2) = (0.0f32, 0.0f32, 0.0f32);
    let raw: Vec<f32> = (0..n)
        .map(|_| {
            let w = rng.next_f32() * 2.0 - 1.0;
            b0 = 0.99765 * b0 + w * 0.0990460;
            b1 = 0.96300 * b1 + w * 0.2965164;
            b2 = 0.57000 * b2 + w * 1.0526913;
            b0 + b1 + b2 + w * 0.1848
        })
        .collect();
    normalize(raw, rms_db)
}

/// Fan / air-conditioner like noise: low-passed broadband rumble plus a motor tone.
pub fn fan_noise(n: usize, rms_db: f32, seed: u32) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let mut lp = Biquad::design(FilterKind::LowPass, SR, 1_200.0, 0.707, 0.0);
    let raw: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / SR;
            let w = rng.next_f32() * 2.0 - 1.0;
            lp.process(w) + 0.05 * (2.0 * PI * 120.0 * t).sin()
        })
        .collect();
    normalize(raw, rms_db)
}

/// Mains hum: 50 Hz fundamental with harmonics.
pub fn hum(n: usize, rms_db: f32) -> Vec<f32> {
    let raw: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / SR;
            (1..=6)
                .map(|h| (2.0 * PI * 50.0 * h as f32 * t).sin() / h as f32)
                .sum()
        })
        .collect();
    normalize(raw, rms_db)
}

/// Keyboard typing: short decaying broadband clicks at irregular intervals.
pub fn keyboard(n: usize, peak: f32, seed: u32) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let mut bp = Biquad::design(FilterKind::BandPass, SR, 3_000.0, 0.8, 0.0);
    let mut out = vec![0.0; n];
    let mut next = 2_000usize;
    while next < n {
        let len = 700.min(n - next);
        let amp = peak * (0.6 + 0.4 * rng.next_f32());
        for k in 0..len {
            let env = (-(k as f32) / 90.0).exp();
            out[next + k] += (rng.next_f32() * 2.0 - 1.0) * env * amp;
        }
        next += 3_500 + (rng.next_f32() * 6_000.0) as usize;
    }
    out.iter().map(|&v| bp.process(v) * 2.0).collect()
}

/// Voiced speech-like signal: glottal pulses through vowel formants with syllable envelope.
pub fn speech(n: usize, f0: f32, peak: f32) -> Vec<f32> {
    let vowels = [
        (700.0, 1_220.0, 2_600.0),
        (300.0, 2_300.0, 3_000.0),
        (500.0, 900.0, 2_400.0),
    ];
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut filters: Vec<[Biquad; 3]> = vowels
        .iter()
        .map(|&(a, b, c)| {
            [
                Biquad::design(FilterKind::BandPass, SR, a, 6.0, 0.0),
                Biquad::design(FilterKind::BandPass, SR, b, 8.0, 0.0),
                Biquad::design(FilterKind::BandPass, SR, c, 10.0, 0.0),
            ]
        })
        .collect();
    for i in 0..n {
        let t = i as f32 / SR;
        let syllable = (t * 3.0) as usize % vowels.len();
        let vib = 1.0 + 0.03 * (2.0 * PI * 4.5 * t).sin();
        phase += f0 * vib / SR;
        let pulse = if phase >= 1.0 {
            phase -= 1.0;
            1.0
        } else {
            0.0
        };
        let env = (0.5 - 0.5 * (2.0 * PI * 3.0 * t).cos()).powf(0.7);
        let f = &mut filters[syllable];
        let s = f[0].process(pulse) + 0.5 * f[1].process(pulse) + 0.25 * f[2].process(pulse);
        out.push(s * env);
    }
    let max = out.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-9);
    out.iter().map(|v| v / max * peak).collect()
}

fn normalize(x: Vec<f32>, rms_db: f32) -> Vec<f32> {
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32)
        .sqrt()
        .max(1e-12);
    let g = 10f32.powf(rms_db / 20.0) / rms;
    x.into_iter().map(|v| v * g).collect()
}

pub fn rms_db(x: &[f32]) -> f32 {
    let r = (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
    20.0 * r.max(1e-10).log10()
}

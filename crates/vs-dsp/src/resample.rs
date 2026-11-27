//! Streaming, variable-ratio polyphase windowed-sinc resampler.
//!
//! Used for (a) converting device sample rates to/from the internal 48 kHz rate and (b) clock
//! drift compensation between independent audio devices (the ratio can be nudged per callback).
//! It is also used offline to convert imported sound files.
//!
//! All buffers are allocated in [`Resampler::new`]; `push`/`pop` never allocate.

use std::f64::consts::PI;

const TAPS: usize = 32;
const PHASES: usize = 256;
const KAISER_BETA: f64 = 8.6;
pub const MAX_CHANNELS: usize = 2;

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let y = x * x / 4.0;
    for k in 1..50 {
        term *= y / (k as f64 * k as f64);
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

pub struct Resampler {
    channels: usize,
    table: Vec<f32>,
    buf: Vec<f32>,
    cap_frames: usize,
    len: usize,
    pos: f64,
    nominal: f64,
    step: f64,
}

impl Resampler {
    /// `in_rate`/`out_rate` in Hz, `channels` 1 or 2, `capacity_frames` = max buffered input.
    pub fn new(in_rate: u32, out_rate: u32, channels: usize, capacity_frames: usize) -> Self {
        assert!((1..=MAX_CHANNELS).contains(&channels));
        let nominal = in_rate as f64 / out_rate as f64;
        // When downsampling, lower the cut-off to avoid aliasing.
        // At exactly 1:1 a full-band kernel is a perfect identity at integer positions, which keeps
        // same-rate devices bit-transparent while still allowing tiny drift corrections.
        let cutoff = if (nominal - 1.0).abs() < 1e-9 {
            1.0
        } else if nominal > 1.0 {
            0.94 / nominal
        } else {
            0.94
        };
        let half = (TAPS / 2) as f64;
        let mut table = vec![0.0f32; (PHASES + 1) * TAPS];
        for ph in 0..=PHASES {
            let frac = ph as f64 / PHASES as f64;
            let mut row = [0.0f64; TAPS];
            for (i, r) in row.iter_mut().enumerate() {
                let d = i as f64 - half + 1.0 - frac;
                let s = if d.abs() < 1e-12 {
                    cutoff
                } else {
                    (PI * cutoff * d).sin() / (PI * d)
                };
                let x = d / half;
                let w = if x.abs() <= 1.0 {
                    bessel_i0(KAISER_BETA * (1.0 - x * x).sqrt()) / bessel_i0(KAISER_BETA)
                } else {
                    0.0
                };
                *r = s * w;
            }
            let sum: f64 = row.iter().sum();
            for i in 0..TAPS {
                table[ph * TAPS + i] = (row[i] / sum) as f32;
            }
        }
        let cap_frames = capacity_frames.max(TAPS * 4);
        let mut r = Self {
            channels,
            table,
            buf: vec![0.0; cap_frames * channels],
            cap_frames,
            len: 0,
            pos: 0.0,
            nominal,
            step: nominal,
        };
        r.reset();
        r
    }

    pub fn reset(&mut self) {
        // Pre-roll with silence so the first real sample is centred under the kernel.
        let pre = TAPS / 2 - 1;
        self.buf.fill(0.0);
        self.len = pre;
        self.pos = pre as f64;
        self.step = self.nominal;
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Nominal input-frames-per-output-frame ratio.
    pub fn nominal_ratio(&self) -> f64 {
        self.nominal
    }

    /// Fine-tune the conversion ratio (e.g. `1.0005` consumes input 0.05 % faster).
    pub fn set_adjust(&mut self, factor: f64) {
        self.step = self.nominal * factor.clamp(0.9, 1.1);
    }

    /// Latency in input frames introduced by the filter.
    pub fn latency_frames() -> usize {
        TAPS / 2
    }

    /// Number of buffered input frames not yet fully consumed.
    pub fn buffered(&self) -> f64 {
        self.len as f64 - self.pos
    }

    fn compact(&mut self) {
        let first_needed = (self.pos.floor() as isize - (TAPS as isize / 2 - 1)).max(0) as usize;
        if first_needed == 0 {
            return;
        }
        let ch = self.channels;
        self.buf.copy_within(first_needed * ch..self.len * ch, 0);
        self.len -= first_needed;
        self.pos -= first_needed as f64;
    }

    /// Append one input frame (`frame.len() == channels`). Returns false if the buffer is full.
    #[inline]
    pub fn push(&mut self, frame: &[f32]) -> bool {
        if self.len >= self.cap_frames {
            self.compact();
            if self.len >= self.cap_frames {
                return false;
            }
        }
        let ch = self.channels;
        let o = self.len * ch;
        self.buf[o..o + ch].copy_from_slice(&frame[..ch]);
        self.len += 1;
        true
    }

    /// True if enough input is buffered to produce the next output frame.
    #[inline]
    pub fn can_pop(&self) -> bool {
        (self.pos.floor() as usize) + TAPS / 2 < self.len
    }

    /// Produce one output frame into `out` (`out.len() >= channels`). Call only if `can_pop()`.
    #[inline]
    pub fn pop(&mut self, out: &mut [f32]) {
        let base = self.pos.floor();
        let frac = self.pos - base;
        let base = base as usize;
        let phf = frac * PHASES as f64;
        let ph = (phf as usize).min(PHASES - 1);
        let t = (phf - ph as f64) as f32;
        let row_a = &self.table[ph * TAPS..ph * TAPS + TAPS];
        let row_b = &self.table[(ph + 1) * TAPS..(ph + 1) * TAPS + TAPS];
        let start = base + 1 - TAPS / 2;
        let ch = self.channels;
        let mut acc = [0.0f32; MAX_CHANNELS];
        for i in 0..TAPS {
            let k = row_a[i] + (row_b[i] - row_a[i]) * t;
            let idx = (start + i) * ch;
            for (a, &s) in acc.iter_mut().zip(&self.buf[idx..idx + ch]) {
                *a += s * k;
            }
        }
        out[..ch].copy_from_slice(&acc[..ch]);
        self.pos += self.step;
    }
}

/// Offline conversion of an interleaved buffer.
pub fn resample_interleaved(
    input: &[f32],
    channels: usize,
    in_rate: u32,
    out_rate: u32,
) -> Vec<f32> {
    if in_rate == out_rate {
        return input.to_vec();
    }
    let frames = input.len() / channels;
    let expected = ((frames as f64) * out_rate as f64 / in_rate as f64).round() as usize;
    let mut r = Resampler::new(in_rate, out_rate, channels, 8_192);
    let mut out = Vec::with_capacity(expected * channels + 16);
    let mut frame = [0.0f32; MAX_CHANNELS];
    let silence = [0.0f32; MAX_CHANNELS];
    let mut produced = 0;
    let mut fed = 0;
    while produced < expected {
        if r.can_pop() {
            r.pop(&mut frame);
            out.extend_from_slice(&frame[..channels]);
            produced += 1;
        } else if fed < frames {
            r.push(&input[fed * channels..(fed + 1) * channels]);
            fed += 1;
        } else {
            r.push(&silence[..channels]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI as PI32;

    fn tone(freq: f32, rate: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| 0.5 * (2.0 * PI32 * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    /// Goertzel magnitude of `freq` in `x` sampled at `rate`.
    fn goertzel(x: &[f32], freq: f32, rate: u32) -> f32 {
        let w = 2.0 * std::f64::consts::PI * freq as f64 / rate as f64;
        let c = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for &v in x {
            let s0 = v as f64 + c * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        ((s1 * s1 + s2 * s2 - c * s1 * s2).sqrt() / x.len() as f64 * 2.0) as f32
    }

    #[test]
    fn identity_rate_passes_signal_through() {
        let x = tone(1_000.0, 48_000, 4_800);
        let y = resample_interleaved(&x, 1, 48_000, 48_000);
        assert_eq!(x, y);
        // Streaming path with ratio 1.0 is also exact (after the filter latency).
        let mut r = Resampler::new(48_000, 48_000, 1, 1024);
        let mut out = Vec::new();
        for &v in &x {
            r.push(&[v]);
            while r.can_pop() {
                let mut o = [0.0];
                r.pop(&mut o);
                out.push(o[0]);
            }
        }
        for i in 0..out.len() {
            assert!((out[i] - x[i]).abs() < 1e-5, "i={i}");
        }
    }

    #[test]
    fn converts_44k1_to_48k_preserving_frequency_and_level() {
        let x = tone(1_000.0, 44_100, 44_100);
        let y = resample_interleaved(&x, 1, 44_100, 48_000);
        assert!((y.len() as i64 - 48_000).abs() <= 1);
        let seg = &y[4_800..43_200];
        let at = goertzel(seg, 1_000.0, 48_000);
        let off = goertzel(seg, 1_088.0, 48_000);
        assert!((at - 0.5).abs() < 0.01, "level {at}");
        assert!(off < 0.01, "leak {off}");
    }

    #[test]
    fn downsampling_rejects_aliases() {
        // 30 kHz tone at 96 kHz must not alias into the 48 kHz output (would land at 18 kHz).
        let x = tone(30_000.0, 96_000, 96_000);
        let y = resample_interleaved(&x, 1, 96_000, 48_000);
        let alias = goertzel(&y[4_800..43_200], 18_000.0, 48_000);
        assert!(alias < 0.005, "alias {alias}");
    }

    #[test]
    fn stereo_channels_stay_separate() {
        let l = tone(500.0, 44_100, 22_050);
        let r = tone(2_000.0, 44_100, 22_050);
        let inter: Vec<f32> = l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect();
        let y = resample_interleaved(&inter, 2, 44_100, 48_000);
        let yl: Vec<f32> = y.iter().step_by(2).cloned().collect();
        let yr: Vec<f32> = y.iter().skip(1).step_by(2).cloned().collect();
        assert!(goertzel(&yl[2_000..20_000], 500.0, 48_000) > 0.45);
        assert!(goertzel(&yl[2_000..20_000], 2_000.0, 48_000) < 0.01);
        assert!(goertzel(&yr[2_000..20_000], 2_000.0, 48_000) > 0.45);
    }

    #[test]
    fn adjust_changes_consumption_rate() {
        let mut r = Resampler::new(48_000, 48_000, 1, 200_000);
        r.set_adjust(1.01);
        let mut produced = 0;
        for _ in 0..100_000 {
            r.push(&[0.1]);
            while r.can_pop() {
                let mut o = [0.0];
                r.pop(&mut o);
                produced += 1;
            }
        }
        let ratio = 100_000.0 / produced as f64;
        assert!((ratio - 1.01).abs() < 0.001, "ratio {ratio}");
    }

    #[test]
    fn bounded_memory_under_continuous_streaming() {
        let mut r = Resampler::new(44_100, 48_000, 2, 1_024);
        let mut o = [0.0; 2];
        for _ in 0..1_000_000 {
            assert!(r.push(&[0.1, -0.1]));
            while r.can_pop() {
                r.pop(&mut o);
            }
        }
        assert!(r.buffered() < 64.0);
    }
}

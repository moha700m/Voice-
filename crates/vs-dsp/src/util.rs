//! Small numeric helpers shared by every DSP block.

/// Convert decibels to linear gain.
#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}

/// Convert linear gain/amplitude to decibels (floored at -200 dB).
#[inline]
pub fn lin_to_db(x: f32) -> f32 {
    if x <= 1e-10 {
        -200.0
    } else {
        20.0 * x.log10()
    }
}

/// Semitones to frequency ratio.
#[inline]
pub fn semitones_to_ratio(st: f32) -> f32 {
    2f32.powf(st / 12.0)
}

/// One-pole smoothing coefficient for a time constant in milliseconds.
#[inline]
pub fn time_coeff(ms: f32, sample_rate: f32) -> f32 {
    if ms <= 0.0 {
        0.0
    } else {
        (-1.0 / (ms * 0.001 * sample_rate)).exp()
    }
}

/// Flush tiny values to zero to avoid denormal slowdowns in recursive filters.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1.0e-20 {
        0.0
    } else {
        x
    }
}

/// Replace NaN/inf with silence. Used as a last line of defence at stage boundaries.
#[inline]
pub fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// One-pole parameter smoother (used for gains and wet/dry mixes to avoid zipper noise).
#[derive(Debug, Clone, Copy)]
pub struct Smoothed {
    current: f32,
    target: f32,
    coeff: f32,
}

impl Smoothed {
    pub fn new(value: f32, time_ms: f32, sample_rate: f32) -> Self {
        Self {
            current: value,
            target: value,
            coeff: time_coeff(time_ms, sample_rate),
        }
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn set_immediate(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn current(&self) -> f32 {
        self.current
    }

    /// True when the value has (practically) reached its target.
    #[inline]
    pub fn is_settled(&self) -> bool {
        (self.current - self.target).abs() < 1.0e-5
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let next = self.target + (self.current - self.target) * self.coeff;
        // With f32 the exponential approach can stall a few ULPs short of the target; snap when no
        // further progress is possible so `is_settled` is guaranteed to become true.
        self.current = if next == self.current || (next - self.target).abs() < 1.0e-7 {
            self.target
        } else {
            next
        };
        self.current
    }
}

/// Tiny xorshift PRNG (deterministic, allocation free, real-time safe).
#[derive(Debug, Clone, Copy)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Uniform value in [0, 1).
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_roundtrip() {
        for db in [-60.0f32, -12.0, 0.0, 6.0, 12.0] {
            assert!((lin_to_db(db_to_lin(db)) - db).abs() < 1e-3);
        }
        assert!((db_to_lin(-6.0206) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn semitone_ratio() {
        assert!((semitones_to_ratio(12.0) - 2.0).abs() < 1e-6);
        assert!((semitones_to_ratio(-12.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn smoother_converges() {
        let mut s = Smoothed::new(0.0, 5.0, 48_000.0);
        s.set_target(1.0);
        for _ in 0..4800 {
            s.next();
        }
        assert!(s.is_settled());
        assert_eq!(s.current(), 1.0);
    }

    #[test]
    fn rng_is_uniformish() {
        let mut r = Rng::new(1234);
        let mean: f32 = (0..10_000).map(|_| r.next_f32()).sum::<f32>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.02);
    }
}

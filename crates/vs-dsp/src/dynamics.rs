//! Dynamics processors: noise gate, downward expander, compressor, de-esser,
//! automatic gain control and a look-ahead brick-wall limiter.
//!
//! All processors are allocation free after construction.

use crate::biquad::{Biquad, FilterKind};
use crate::util::{db_to_lin, lin_to_db, time_coeff};

/// Peak envelope follower with separate attack and release.
#[derive(Debug, Clone, Copy)]
pub struct Envelope {
    att: f32,
    rel: f32,
    env: f32,
}

impl Envelope {
    pub fn new(attack_ms: f32, release_ms: f32, sr: f32) -> Self {
        Self {
            att: time_coeff(attack_ms, sr),
            rel: time_coeff(release_ms, sr),
            env: 0.0,
        }
    }

    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32, sr: f32) {
        self.att = time_coeff(attack_ms, sr);
        self.rel = time_coeff(release_ms, sr);
    }

    #[inline]
    pub fn process(&mut self, x_abs: f32) -> f32 {
        let c = if x_abs > self.env { self.att } else { self.rel };
        self.env = x_abs + (self.env - x_abs) * c;
        self.env
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.env
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Noise gate
// ---------------------------------------------------------------------------

/// Classic noise gate with hysteresis, hold and smooth gain ramps.
#[derive(Debug, Clone)]
pub struct NoiseGate {
    sr: f32,
    env: Envelope,
    open_thr: f32,
    close_thr: f32,
    hold_samples: u32,
    hold: u32,
    open: bool,
    floor: f32,
    gain: f32,
    att: f32,
    rel: f32,
}

impl NoiseGate {
    pub fn new(sr: f32) -> Self {
        let mut g = Self {
            sr,
            env: Envelope::new(0.5, 30.0, sr),
            open_thr: 0.0,
            close_thr: 0.0,
            hold_samples: 0,
            hold: 0,
            open: false,
            floor: 0.0,
            gain: 0.0,
            att: 0.0,
            rel: 0.0,
        };
        g.configure(-45.0, 1.0, 80.0, 150.0, -60.0);
        g
    }

    /// `threshold_db`: opening level; the gate closes 4 dB lower (hysteresis).
    pub fn configure(
        &mut self,
        threshold_db: f32,
        attack_ms: f32,
        hold_ms: f32,
        release_ms: f32,
        range_db: f32,
    ) {
        self.open_thr = db_to_lin(threshold_db);
        self.close_thr = db_to_lin(threshold_db - 4.0);
        self.hold_samples = (hold_ms.max(0.0) * 0.001 * self.sr) as u32;
        self.floor = db_to_lin(range_db.min(0.0));
        self.att = time_coeff(attack_ms.max(0.05), self.sr);
        self.rel = time_coeff(release_ms.max(1.0), self.sr);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let level = self.env.process(x.abs());
        if level >= self.open_thr {
            self.open = true;
            self.hold = self.hold_samples;
        } else if level < self.close_thr {
            if self.hold > 0 {
                self.hold -= 1;
            } else {
                self.open = false;
            }
        }
        let target = if self.open { 1.0 } else { self.floor };
        let c = if target > self.gain {
            self.att
        } else {
            self.rel
        };
        self.gain = target + (self.gain - target) * c;
        x * self.gain
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }

    pub fn reset(&mut self) {
        self.env.reset();
        self.open = false;
        self.hold = 0;
        self.gain = self.floor;
    }
}

// ---------------------------------------------------------------------------
// Downward expander
// ---------------------------------------------------------------------------

/// Downward expander: smoothly reduces level below a threshold (gentler than a gate).
#[derive(Debug, Clone)]
pub struct Expander {
    sr: f32,
    env: Envelope,
    thr_db: f32,
    ratio: f32,
    range_db: f32,
    gain_db: f32,
    att: f32,
    rel: f32,
}

impl Expander {
    pub fn new(sr: f32) -> Self {
        let mut e = Self {
            sr,
            env: Envelope::new(2.0, 60.0, sr),
            thr_db: -50.0,
            ratio: 2.0,
            range_db: -18.0,
            gain_db: 0.0,
            att: 0.0,
            rel: 0.0,
        };
        e.configure(-50.0, 2.0, -18.0);
        e
    }

    pub fn configure(&mut self, threshold_db: f32, ratio: f32, range_db: f32) {
        self.thr_db = threshold_db;
        self.ratio = ratio.clamp(1.0, 10.0);
        self.range_db = range_db.min(0.0);
        // Gain opens quickly and closes slowly.
        self.att = time_coeff(2.0, self.sr);
        self.rel = time_coeff(120.0, self.sr);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let level_db = lin_to_db(self.env.process(x.abs()));
        let target = if level_db < self.thr_db {
            ((level_db - self.thr_db) * (self.ratio - 1.0)).max(self.range_db)
        } else {
            0.0
        };
        let c = if target > self.gain_db {
            self.att
        } else {
            self.rel
        };
        self.gain_db = target + (self.gain_db - target) * c;
        x * db_to_lin(self.gain_db)
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.gain_db
    }

    pub fn reset(&mut self) {
        self.env.reset();
        self.gain_db = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Compressor
// ---------------------------------------------------------------------------

/// Feed-forward soft-knee compressor.
#[derive(Debug, Clone)]
pub struct Compressor {
    sr: f32,
    thr_db: f32,
    ratio: f32,
    knee_db: f32,
    makeup: f32,
    att: f32,
    rel: f32,
    gr_db: f32,
    env: Envelope,
}

impl Compressor {
    pub fn new(sr: f32) -> Self {
        let mut c = Self {
            sr,
            thr_db: -18.0,
            ratio: 3.0,
            knee_db: 6.0,
            makeup: 1.0,
            att: 0.0,
            rel: 0.0,
            gr_db: 0.0,
            env: Envelope::new(0.1, 40.0, sr),
        };
        c.configure(-18.0, 3.0, 6.0, 5.0, 80.0, 0.0);
        c
    }

    pub fn configure(
        &mut self,
        threshold_db: f32,
        ratio: f32,
        knee_db: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
    ) {
        self.thr_db = threshold_db;
        self.ratio = ratio.clamp(1.0, 40.0);
        self.knee_db = knee_db.max(0.0);
        self.makeup = db_to_lin(makeup_db);
        self.att = time_coeff(attack_ms.max(0.05), self.sr);
        self.rel = time_coeff(release_ms.max(1.0), self.sr);
    }

    /// Static gain computer: returns gain change in dB (<= 0) for a level in dB.
    pub fn gain_computer(&self, level_db: f32) -> f32 {
        let over = level_db - self.thr_db;
        let slope = 1.0 / self.ratio - 1.0;
        if self.knee_db > 0.0 && (2.0 * over).abs() <= self.knee_db {
            let t = over + self.knee_db * 0.5;
            slope * t * t / (2.0 * self.knee_db)
        } else if over > 0.0 {
            slope * over
        } else {
            0.0
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let level_db = lin_to_db(self.env.process(x.abs()));
        let target = self.gain_computer(level_db);
        let c = if target < self.gr_db {
            self.att
        } else {
            self.rel
        };
        self.gr_db = target + (self.gr_db - target) * c;
        x * db_to_lin(self.gr_db) * self.makeup
    }

    /// Current gain reduction in dB (<= 0).
    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db
    }

    pub fn reset(&mut self) {
        self.env.reset();
        self.gr_db = 0.0;
    }
}

// ---------------------------------------------------------------------------
// De-esser
// ---------------------------------------------------------------------------

/// Dynamic de-esser: a band-pass side-chain detects sibilance and drives the gain of a high-shelf
/// filter (a "dynamic EQ"), so only the sibilant band is reduced and phase stays coherent.
#[derive(Debug, Clone)]
pub struct DeEsser {
    sr: f32,
    side: Biquad,
    shelf: Biquad,
    env: Envelope,
    freq: f32,
    thr_db: f32,
    max_red_db: f32,
    gr_db: f32,
    applied_db: f32,
    counter: u32,
    att: f32,
    rel: f32,
}

impl DeEsser {
    pub fn new(sr: f32) -> Self {
        let mut d = Self {
            sr,
            side: Biquad::default(),
            shelf: Biquad::default(),
            env: Envelope::new(0.5, 40.0, sr),
            freq: 6_500.0,
            thr_db: -30.0,
            max_red_db: -10.0,
            gr_db: 0.0,
            applied_db: 0.0,
            counter: 0,
            att: time_coeff(1.0, sr),
            rel: time_coeff(60.0, sr),
        };
        d.configure(6_500.0, -30.0, -10.0);
        d
    }

    pub fn configure(&mut self, freq: f32, threshold_db: f32, max_reduction_db: f32) {
        self.freq = freq;
        self.side = Biquad::design(FilterKind::BandPass, self.sr, freq, 1.2, 0.0);
        self.thr_db = threshold_db;
        self.max_red_db = max_reduction_db.min(0.0);
        self.applied_db = f32::NAN; // force a coefficient refresh
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let s = self.side.process(x);
        let level_db = lin_to_db(self.env.process(s.abs()));
        let over = level_db - self.thr_db;
        let target = if over > 0.0 {
            (-over * 0.75).max(self.max_red_db)
        } else {
            0.0
        };
        let c = if target < self.gr_db {
            self.att
        } else {
            self.rel
        };
        self.gr_db = target + (self.gr_db - target) * c;
        // Refresh the shelf every 16 samples (cheap, and fast enough for 1 ms attack).
        if self.counter == 0
            && (self.applied_db.is_nan() || (self.gr_db - self.applied_db).abs() >= 0.05)
        {
            self.shelf.set(crate::biquad::Coeffs::new(
                FilterKind::HighShelf,
                self.sr,
                self.freq * 0.85,
                0.707,
                self.gr_db,
            ));
            self.applied_db = self.gr_db;
        }
        self.counter = (self.counter + 1) & 15;
        self.shelf.process(x)
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db
    }

    pub fn reset(&mut self) {
        self.side.reset();
        self.shelf.reset();
        self.env.reset();
        self.gr_db = 0.0;
        self.applied_db = f32::NAN;
    }
}

// ---------------------------------------------------------------------------
// Automatic gain control
// ---------------------------------------------------------------------------

/// Slow automatic gain control that only adapts while voice is present.
#[derive(Debug, Clone)]
pub struct Agc {
    target_db: f32,
    max_gain_db: f32,
    min_gain_db: f32,
    gain_db: f32,
    ms: f32,
    ms_coeff: f32,
    up: f32,
    down: f32,
}

impl Agc {
    pub fn new(sr: f32) -> Self {
        Self {
            target_db: -18.0,
            max_gain_db: 15.0,
            min_gain_db: -12.0,
            gain_db: 0.0,
            ms: 0.0,
            ms_coeff: time_coeff(300.0, sr),
            // Raising gain is slow (≈3 s), lowering is faster (≈0.4 s) to avoid clipping.
            up: time_coeff(3_000.0, sr),
            down: time_coeff(400.0, sr),
        }
    }

    pub fn configure(&mut self, target_db: f32, max_gain_db: f32) {
        self.target_db = target_db.clamp(-40.0, -6.0);
        self.max_gain_db = max_gain_db.clamp(0.0, 30.0);
    }

    /// `voice_active` gates adaptation so background noise is never amplified.
    #[inline]
    pub fn process(&mut self, x: f32, voice_active: bool) -> f32 {
        self.ms = x * x + (self.ms - x * x) * self.ms_coeff;
        if voice_active {
            let rms_db = 10.0 * self.ms.max(1e-12).log10();
            if rms_db > -65.0 {
                let desired = (self.target_db - rms_db).clamp(self.min_gain_db, self.max_gain_db);
                let c = if desired > self.gain_db {
                    self.up
                } else {
                    self.down
                };
                self.gain_db = desired + (self.gain_db - desired) * c;
            }
        }
        x * db_to_lin(self.gain_db)
    }

    pub fn gain_db(&self) -> f32 {
        self.gain_db
    }

    pub fn reset(&mut self) {
        self.ms = 0.0;
        self.gain_db = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Look-ahead limiter
// ---------------------------------------------------------------------------

/// Maximum look-ahead supported (samples).
const LIMITER_MAX_LOOKAHEAD: usize = 512;

/// Stereo-linked look-ahead peak limiter (peak-hold + box smoothing ⇒ never overshoots the ceiling
/// on sample peaks, without hard clipping artefacts).
#[derive(Debug, Clone)]
pub struct Limiter {
    lookahead: usize,
    ceiling: f32,
    delay_l: [f32; LIMITER_MAX_LOOKAHEAD + 1],
    delay_r: [f32; LIMITER_MAX_LOOKAHEAD + 1],
    req: [f32; LIMITER_MAX_LOOKAHEAD + 1],
    hold: [f32; LIMITER_MAX_LOOKAHEAD + 1],
    hold_sum: f64,
    pos: usize,
    gain: f32,
    rel: f32,
    gr_db: f32,
}

impl Limiter {
    pub fn new(sr: f32, lookahead_ms: f32) -> Self {
        let la = ((lookahead_ms * 0.001 * sr) as usize).clamp(1, LIMITER_MAX_LOOKAHEAD);
        Self {
            lookahead: la,
            ceiling: db_to_lin(-1.0),
            delay_l: [0.0; LIMITER_MAX_LOOKAHEAD + 1],
            delay_r: [0.0; LIMITER_MAX_LOOKAHEAD + 1],
            req: [1.0; LIMITER_MAX_LOOKAHEAD + 1],
            hold: [1.0; LIMITER_MAX_LOOKAHEAD + 1],
            hold_sum: (la + 1) as f64,
            pos: 0,
            gain: 1.0,
            rel: time_coeff(80.0, sr),
            gr_db: 0.0,
        }
    }

    pub fn set_ceiling_db(&mut self, db: f32) {
        self.ceiling = db_to_lin(db.clamp(-24.0, 0.0));
    }

    pub fn latency(&self) -> usize {
        self.lookahead
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let n = self.lookahead + 1;
        let peak = l.abs().max(r.abs());
        let required = if peak > self.ceiling {
            self.ceiling / peak
        } else {
            1.0
        };
        self.req[self.pos] = required;
        // Minimum over the look-ahead window (peak hold).
        let mut m = 1.0f32;
        for &v in &self.req[..n] {
            if v < m {
                m = v;
            }
        }
        // Box-filter the held gain so the ramp completes exactly when the peak leaves the delay.
        self.hold_sum += m as f64 - self.hold[self.pos] as f64;
        self.hold[self.pos] = m;
        let target = (self.hold_sum / n as f64) as f32;
        if target < self.gain {
            self.gain = target;
        } else {
            self.gain = target + (self.gain - target) * self.rel;
        }
        // Audio is delayed by exactly `lookahead` samples: by the time a peak reaches the output
        // every held value inside the box window already includes it.
        self.delay_l[self.pos] = l;
        self.delay_r[self.pos] = r;
        let read = if self.pos + 1 >= n { 0 } else { self.pos + 1 };
        let out_l = self.delay_l[read];
        let out_r = self.delay_r[read];
        self.pos += 1;
        if self.pos >= n {
            self.pos = 0;
            // Periodically re-sum to cancel floating point drift.
            self.hold_sum = self.hold[..n].iter().map(|&v| v as f64).sum();
        }
        self.gr_db = lin_to_db(self.gain);
        // Final safety clamp guarantees the ceiling even under pathological input.
        let g = self.gain;
        (
            (out_l * g).clamp(-self.ceiling, self.ceiling),
            (out_r * g).clamp(-self.ceiling, self.ceiling),
        )
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db
    }

    pub fn reset(&mut self) {
        self.delay_l.fill(0.0);
        self.delay_r.fill(0.0);
        self.req.fill(1.0);
        self.hold.fill(1.0);
        self.hold_sum = (self.lookahead + 1) as f64;
        self.gain = 1.0;
        self.pos = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (2.0 * PI * freq * i as f32 / SR).sin())
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn gate_closes_on_quiet_signal_and_opens_on_loud() {
        let mut g = NoiseGate::new(SR);
        g.configure(-40.0, 1.0, 20.0, 50.0, -60.0);
        let quiet = sine(300.0, db_to_lin(-60.0), 24_000);
        let out: Vec<f32> = quiet.iter().map(|&x| g.process(x)).collect();
        assert!(rms(&out[12_000..]) < rms(&quiet[12_000..]) * 0.01);
        assert!(!g.is_open());
        let loud = sine(300.0, db_to_lin(-10.0), 24_000);
        let out: Vec<f32> = loud.iter().map(|&x| g.process(x)).collect();
        assert!(g.is_open());
        assert!((rms(&out[12_000..]) / rms(&loud[12_000..]) - 1.0).abs() < 0.01);
    }

    #[test]
    fn expander_reduces_below_threshold_only() {
        let mut e = Expander::new(SR);
        e.configure(-40.0, 3.0, -30.0);
        let quiet = sine(500.0, db_to_lin(-55.0), 48_000);
        let out: Vec<f32> = quiet.iter().map(|&x| e.process(x)).collect();
        let red = lin_to_db(rms(&out[24_000..]) / rms(&quiet[24_000..]));
        assert!(red < -15.0, "reduction {red}");
        e.reset();
        let loud = sine(500.0, db_to_lin(-10.0), 48_000);
        let out: Vec<f32> = loud.iter().map(|&x| e.process(x)).collect();
        let red = lin_to_db(rms(&out[24_000..]) / rms(&loud[24_000..]));
        assert!(red.abs() < 0.2, "reduction {red}");
    }

    #[test]
    fn compressor_static_curve() {
        let mut c = Compressor::new(SR);
        c.configure(-20.0, 4.0, 0.0, 1.0, 50.0, 0.0);
        assert_eq!(c.gain_computer(-30.0), 0.0);
        assert!((c.gain_computer(-0.0) - (-15.0)).abs() < 1e-4);
        let x = sine(1_000.0, db_to_lin(-4.0), 48_000);
        let out: Vec<f32> = x.iter().map(|&v| c.process(v)).collect();
        // Peak level -4 dBFS -> 16 dB over -> 12 dB reduction (peak detector).
        assert!(c.gain_reduction_db() < -10.0 && c.gain_reduction_db() > -13.0);
        assert!(rms(&out[24_000..]) < rms(&x[24_000..]) * 0.35);
    }

    #[test]
    fn limiter_never_exceeds_ceiling() {
        let mut l = Limiter::new(SR, 1.5);
        l.set_ceiling_db(-1.0);
        let ceiling = db_to_lin(-1.0);
        let x = sine(220.0, 3.0, 48_000);
        let mut max = 0.0f32;
        for &v in &x {
            let (a, b) = l.process(v, -v);
            max = max.max(a.abs()).max(b.abs());
        }
        assert!(max <= ceiling + 1e-6, "max {max}");
        assert!(l.gain_reduction_db() < -9.0);
    }

    #[test]
    fn limiter_is_transparent_below_ceiling() {
        let mut l = Limiter::new(SR, 1.5);
        let la = l.latency();
        let x = sine(440.0, 0.3, 4_800);
        let mut out = Vec::new();
        for &v in &x {
            out.push(l.process(v, v).0);
        }
        for i in la..x.len() {
            assert!((out[i] - x[i - la]).abs() < 1e-6);
        }
    }

    #[test]
    fn deesser_targets_high_band() {
        let mut d = DeEsser::new(SR);
        d.configure(6_500.0, -30.0, -12.0);
        let hi = sine(7_000.0, 0.5, 48_000);
        let out: Vec<f32> = hi.iter().map(|&v| d.process(v)).collect();
        assert!(rms(&out[24_000..]) < rms(&hi[24_000..]) * 0.6);
        d.reset();
        let lo = sine(300.0, 0.5, 48_000);
        let out: Vec<f32> = lo.iter().map(|&v| d.process(v)).collect();
        assert!((rms(&out[24_000..]) / rms(&lo[24_000..]) - 1.0).abs() < 0.05);
    }

    #[test]
    fn agc_raises_quiet_voice_but_not_noise() {
        let mut a = Agc::new(SR);
        a.configure(-18.0, 15.0);
        let quiet = sine(200.0, db_to_lin(-30.0), 48_000 * 8);
        for &v in &quiet {
            a.process(v, true);
        }
        assert!(a.gain_db() > 8.0, "gain {}", a.gain_db());
        let mut b = Agc::new(SR);
        for &v in &quiet {
            b.process(v, false);
        }
        assert_eq!(b.gain_db(), 0.0);
    }
}

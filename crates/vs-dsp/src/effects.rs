//! Time-domain effects. Every effect pre-allocates its buffers at construction time so that
//! configuring or processing never allocates on the audio thread.

use crate::biquad::{Biquad, Coeffs, FilterKind, OnePole};
use crate::params::{BandMode, DistortionKind};
use crate::util::{db_to_lin, flush};
use std::f32::consts::PI;

// ---------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------

/// Power-of-two circular delay line with fractional (linear-interpolated) taps.
#[derive(Debug, Clone)]
pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    write: usize,
}

impl DelayLine {
    pub fn new(max_delay: usize) -> Self {
        let cap = (max_delay + 4).next_power_of_two();
        Self {
            buf: vec![0.0; cap],
            mask: cap - 1,
            write: 0,
        }
    }

    pub fn max_delay(&self) -> usize {
        self.buf.len() - 4
    }

    /// Sample written `d` samples ago (`d >= 1`), before the next `push`.
    #[inline]
    pub fn tap(&self, d: f32) -> f32 {
        let d = d.clamp(1.0, self.max_delay() as f32);
        let di = d as usize;
        let frac = d - di as f32;
        let a = self.buf[(self.write.wrapping_sub(di)) & self.mask];
        let b = self.buf[(self.write.wrapping_sub(di + 1)) & self.mask];
        a + (b - a) * frac
    }

    #[inline]
    pub fn tap_int(&self, d: usize) -> f32 {
        self.buf[(self.write.wrapping_sub(d.max(1))) & self.mask]
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.buf[self.write] = x;
        self.write = (self.write + 1) & self.mask;
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

/// Sine LFO with phase offset support.
#[derive(Debug, Clone, Copy)]
pub struct Lfo {
    phase: f32,
    inc: f32,
}

impl Lfo {
    pub fn new(rate_hz: f32, sr: f32) -> Self {
        Self {
            phase: 0.0,
            inc: rate_hz / sr,
        }
    }

    pub fn set_rate(&mut self, rate_hz: f32, sr: f32) {
        self.inc = rate_hz.max(0.0) / sr;
    }

    /// Advance and return sin(2π·phase) and sin(2π·(phase + offset)).
    #[inline]
    pub fn next_pair(&mut self, offset: f32) -> (f32, f32) {
        let a = (2.0 * PI * self.phase).sin();
        let mut p2 = self.phase + offset;
        if p2 >= 1.0 {
            p2 -= 1.0;
        }
        let b = (2.0 * PI * p2).sin();
        self.phase += self.inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        (a, b)
    }
}

/// Linear ramp used to switch an effect on/off without clicks.
#[derive(Debug, Clone, Copy)]
pub struct Toggle {
    mix: f32,
    step: f32,
    on: bool,
}

impl Toggle {
    pub fn new(sr: f32, ramp_ms: f32) -> Self {
        Self {
            mix: 0.0,
            step: 1.0 / (ramp_ms * 0.001 * sr).max(1.0),
            on: false,
        }
    }

    /// Returns true on a rising edge (effect was fully off and is being switched on), so callers
    /// can clear stale state.
    #[inline]
    pub fn set(&mut self, on: bool) -> bool {
        let rising = on && !self.on && self.mix == 0.0;
        self.on = on;
        rising
    }

    #[inline]
    pub fn is_off(&self) -> bool {
        !self.on && self.mix == 0.0
    }

    #[inline]
    pub fn tick(&mut self) -> f32 {
        if self.on {
            self.mix = (self.mix + self.step).min(1.0);
        } else {
            self.mix = (self.mix - self.step).max(0.0);
        }
        self.mix
    }
}

// ---------------------------------------------------------------------------
// Reverb (Freeverb topology, Jezar at Dreampoint — public domain)
// ---------------------------------------------------------------------------

const COMB_TUNING: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_TUNING: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;

#[derive(Debug, Clone)]
struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
            store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.store = flush(out * (1.0 - damp) + self.store * damp);
        self.buf[self.idx] = x + self.store * feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.store = 0.0;
    }
}

#[derive(Debug, Clone)]
struct AllPass {
    buf: Vec<f32>,
    idx: usize,
}

impl AllPass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let b = self.buf[self.idx];
        let out = b - x;
        self.buf[self.idx] = flush(x + b * 0.5);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

/// Stereo reverb with pre-delay. Mono input, stereo wet output.
#[derive(Debug, Clone)]
pub struct Reverb {
    sr: f32,
    combs_l: Vec<Comb>,
    combs_r: Vec<Comb>,
    ap_l: Vec<AllPass>,
    ap_r: Vec<AllPass>,
    predelay: DelayLine,
    predelay_samples: f32,
    feedback: f32,
    damp: f32,
    wet1: f32,
    wet2: f32,
    mix: f32,
    tone: OnePole,
}

impl Reverb {
    pub fn new(sr: f32) -> Self {
        let scale = sr / 44_100.0;
        let len = |t: usize| ((t as f32) * scale) as usize;
        Self {
            sr,
            combs_l: COMB_TUNING.iter().map(|&t| Comb::new(len(t))).collect(),
            combs_r: COMB_TUNING
                .iter()
                .map(|&t| Comb::new(len(t + STEREO_SPREAD)))
                .collect(),
            ap_l: ALLPASS_TUNING
                .iter()
                .map(|&t| AllPass::new(len(t)))
                .collect(),
            ap_r: ALLPASS_TUNING
                .iter()
                .map(|&t| AllPass::new(len(t + STEREO_SPREAD)))
                .collect(),
            predelay: DelayLine::new((0.25 * sr) as usize),
            predelay_samples: 1.0,
            feedback: 0.84,
            damp: 0.2,
            wet1: 1.0,
            wet2: 0.0,
            mix: 0.25,
            tone: OnePole::lowpass(9_000.0, sr),
        }
    }

    /// `size`, `damping`, `width` in 0..1, `mix` 0..1 wet level.
    pub fn configure(&mut self, size: f32, damping: f32, width: f32, mix: f32, predelay_ms: f32) {
        self.feedback = 0.7 + size.clamp(0.0, 1.0) * 0.28;
        self.damp = damping.clamp(0.0, 1.0) * 0.4;
        let width = width.clamp(0.0, 1.0);
        self.wet1 = 0.5 * (1.0 + width);
        self.wet2 = 0.5 * (1.0 - width);
        self.mix = mix.clamp(0.0, 1.0);
        self.predelay_samples = (predelay_ms.clamp(0.0, 200.0) * 0.001 * self.sr).max(1.0);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        self.predelay.push(x);
        let input = self.tone.process(self.predelay.tap(self.predelay_samples)) * 0.015;
        let mut l = 0.0;
        let mut r = 0.0;
        for c in self.combs_l.iter_mut() {
            l += c.process(input, self.feedback, self.damp);
        }
        for c in self.combs_r.iter_mut() {
            r += c.process(input, self.feedback, self.damp);
        }
        for a in self.ap_l.iter_mut() {
            l = a.process(l);
        }
        for a in self.ap_r.iter_mut() {
            r = a.process(r);
        }
        // Wet gain chosen so a full mix sounds roughly as loud as the dry voice.
        let g = self.mix * 3.0;
        let wl = (l * self.wet1 + r * self.wet2) * g;
        let wr = (r * self.wet1 + l * self.wet2) * g;
        (wl, wr)
    }

    pub fn clear(&mut self) {
        self.combs_l.iter_mut().for_each(Comb::clear);
        self.combs_r.iter_mut().for_each(Comb::clear);
        self.ap_l.iter_mut().for_each(AllPass::clear);
        self.ap_r.iter_mut().for_each(AllPass::clear);
        self.predelay.clear();
        self.tone.reset();
    }
}

// ---------------------------------------------------------------------------
// Echo (mono feedback delay with damping) and stereo ping-pong delay
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Echo {
    sr: f32,
    line: DelayLine,
    time: f32,
    time_target: f32,
    feedback: f32,
    mix: f32,
    damp: OnePole,
}

impl Echo {
    pub fn new(sr: f32, max_ms: f32) -> Self {
        Self {
            sr,
            line: DelayLine::new((max_ms * 0.001 * sr) as usize + 8),
            time: 0.3 * sr,
            time_target: 0.3 * sr,
            feedback: 0.35,
            mix: 0.3,
            damp: OnePole::lowpass(5_000.0, sr),
        }
    }

    pub fn configure(&mut self, time_ms: f32, feedback: f32, mix: f32, damping_hz: f32) {
        self.time_target = (time_ms * 0.001 * self.sr).clamp(1.0, self.line.max_delay() as f32);
        self.feedback = feedback.clamp(0.0, 0.92);
        self.mix = mix.clamp(0.0, 1.0);
        self.damp.set_lowpass(damping_hz, self.sr);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        // Glide delay-time changes instead of jumping (prevents clicks).
        self.time += (self.time_target - self.time) * 0.0005;
        let d = self.line.tap(self.time);
        let fb = self.damp.process(d) * self.feedback;
        self.line.push(flush(x + fb));
        x + d * self.mix
    }

    pub fn clear(&mut self) {
        self.line.clear();
        self.damp.reset();
        self.time = self.time_target;
    }
}

#[derive(Debug, Clone)]
pub struct PingPongDelay {
    sr: f32,
    l: DelayLine,
    r: DelayLine,
    time: f32,
    time_target: f32,
    feedback: f32,
    mix: f32,
    ping_pong: bool,
    damp_l: OnePole,
    damp_r: OnePole,
}

impl PingPongDelay {
    pub fn new(sr: f32, max_ms: f32) -> Self {
        let max = (max_ms * 0.001 * sr) as usize + 8;
        Self {
            sr,
            l: DelayLine::new(max),
            r: DelayLine::new(max),
            time: 0.25 * sr,
            time_target: 0.25 * sr,
            feedback: 0.4,
            mix: 0.3,
            ping_pong: true,
            damp_l: OnePole::lowpass(6_000.0, sr),
            damp_r: OnePole::lowpass(6_000.0, sr),
        }
    }

    pub fn configure(&mut self, time_ms: f32, feedback: f32, mix: f32, ping_pong: bool) {
        self.time_target = (time_ms * 0.001 * self.sr).clamp(1.0, self.l.max_delay() as f32);
        self.feedback = feedback.clamp(0.0, 0.9);
        self.mix = mix.clamp(0.0, 1.0);
        self.ping_pong = ping_pong;
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.time += (self.time_target - self.time) * 0.0005;
        let dl = self.l.tap(self.time);
        let dr = self.r.tap(self.time);
        let fl = self.damp_l.process(dl) * self.feedback;
        let fr = self.damp_r.process(dr) * self.feedback;
        if self.ping_pong {
            let mono = 0.5 * (l + r);
            self.l.push(flush(mono + fr));
            self.r.push(flush(fl));
        } else {
            self.l.push(flush(l + fl));
            self.r.push(flush(r + fr));
        }
        (l + dl * self.mix, r + dr * self.mix)
    }

    pub fn clear(&mut self) {
        self.l.clear();
        self.r.clear();
        self.damp_l.reset();
        self.damp_r.reset();
        self.time = self.time_target;
    }
}

// ---------------------------------------------------------------------------
// Modulation: chorus, flanger, phaser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Chorus {
    sr: f32,
    line: DelayLine,
    lfo: Lfo,
    base: f32,
    depth: f32,
    mix: f32,
}

impl Chorus {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            line: DelayLine::new((0.06 * sr) as usize),
            lfo: Lfo::new(0.8, sr),
            base: 0.015 * sr,
            depth: 0.003 * sr,
            mix: 0.5,
        }
    }

    pub fn configure(&mut self, rate_hz: f32, depth_ms: f32, mix: f32) {
        self.lfo.set_rate(rate_hz.clamp(0.05, 8.0), self.sr);
        self.depth = depth_ms.clamp(0.0, 10.0) * 0.001 * self.sr;
        self.base = 0.012 * self.sr + self.depth;
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mono = 0.5 * (l + r);
        self.line.push(mono);
        let (a, b) = self.lfo.next_pair(0.25);
        let wl = self.line.tap(self.base + self.depth * a);
        let wr = self.line.tap(self.base + self.depth * b);
        let dry = 1.0 - 0.5 * self.mix;
        (l * dry + wl * self.mix * 0.7, r * dry + wr * self.mix * 0.7)
    }

    pub fn clear(&mut self) {
        self.line.clear();
    }
}

#[derive(Debug, Clone)]
pub struct Flanger {
    sr: f32,
    l: DelayLine,
    r: DelayLine,
    lfo: Lfo,
    depth: f32,
    feedback: f32,
    mix: f32,
    last_l: f32,
    last_r: f32,
}

impl Flanger {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            l: DelayLine::new((0.03 * sr) as usize),
            r: DelayLine::new((0.03 * sr) as usize),
            lfo: Lfo::new(0.25, sr),
            depth: 0.002 * sr,
            feedback: 0.5,
            mix: 0.5,
            last_l: 0.0,
            last_r: 0.0,
        }
    }

    pub fn configure(&mut self, rate_hz: f32, depth_ms: f32, feedback: f32, mix: f32) {
        self.lfo.set_rate(rate_hz.clamp(0.02, 5.0), self.sr);
        self.depth = depth_ms.clamp(0.1, 10.0) * 0.001 * self.sr;
        self.feedback = feedback.clamp(-0.95, 0.95);
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (a, b) = self.lfo.next_pair(0.25);
        let min = 0.0003 * self.sr;
        let dl = min + self.depth * 0.5 * (1.0 + a);
        let dr = min + self.depth * 0.5 * (1.0 + b);
        self.l.push(flush(l + self.last_l * self.feedback));
        self.r.push(flush(r + self.last_r * self.feedback));
        self.last_l = self.l.tap(dl);
        self.last_r = self.r.tap(dr);
        let dry = 1.0 - 0.5 * self.mix;
        (
            l * dry + self.last_l * self.mix * 0.7,
            r * dry + self.last_r * self.mix * 0.7,
        )
    }

    pub fn clear(&mut self) {
        self.l.clear();
        self.r.clear();
        self.last_l = 0.0;
        self.last_r = 0.0;
    }
}

const PHASER_STAGES: usize = 6;

#[derive(Debug, Clone)]
pub struct Phaser {
    sr: f32,
    lfo: Lfo,
    depth: f32,
    feedback: f32,
    mix: f32,
    state_l: [(f32, f32); PHASER_STAGES],
    state_r: [(f32, f32); PHASER_STAGES],
    coef_l: f32,
    coef_r: f32,
    fb_l: f32,
    fb_r: f32,
    counter: u32,
}

impl Phaser {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            lfo: Lfo::new(0.4, sr),
            depth: 0.7,
            feedback: 0.5,
            mix: 0.5,
            state_l: [(0.0, 0.0); PHASER_STAGES],
            state_r: [(0.0, 0.0); PHASER_STAGES],
            coef_l: 0.0,
            coef_r: 0.0,
            fb_l: 0.0,
            fb_r: 0.0,
            counter: 0,
        }
    }

    pub fn configure(&mut self, rate_hz: f32, depth: f32, feedback: f32, mix: f32) {
        self.lfo.set_rate(rate_hz.clamp(0.02, 8.0), self.sr);
        self.depth = depth.clamp(0.0, 1.0);
        self.feedback = feedback.clamp(0.0, 0.9);
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline]
    fn allpass_coef(freq: f32, sr: f32) -> f32 {
        let t = (PI * freq / sr).tan();
        (1.0 - t) / (1.0 + t)
    }

    #[inline]
    fn run(states: &mut [(f32, f32); PHASER_STAGES], a: f32, x: f32) -> f32 {
        let mut v = x;
        for s in states.iter_mut() {
            // First order allpass: y = -a·x + x1 + a·y1
            let y = -a * v + s.0 + a * s.1;
            s.0 = v;
            s.1 = flush(y);
            v = y;
        }
        v
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (a, b) = self.lfo.next_pair(0.25);
        if self.counter == 0 {
            // Sweep 200 Hz .. 200·(1+9·depth) Hz on a log scale; coefficients updated every 8 samples.
            let span = 1.0 + 9.0 * self.depth;
            let fl = 200.0 * span.powf(0.5 * (1.0 + a));
            let fr = 200.0 * span.powf(0.5 * (1.0 + b));
            self.coef_l = Self::allpass_coef(fl, self.sr);
            self.coef_r = Self::allpass_coef(fr, self.sr);
        }
        self.counter = (self.counter + 1) & 7;
        let yl = Self::run(
            &mut self.state_l,
            self.coef_l,
            l + self.fb_l * self.feedback,
        );
        let yr = Self::run(
            &mut self.state_r,
            self.coef_r,
            r + self.fb_r * self.feedback,
        );
        self.fb_l = yl;
        self.fb_r = yr;
        let dry = 1.0 - 0.5 * self.mix;
        (l * dry + yl * self.mix * 0.7, r * dry + yr * self.mix * 0.7)
    }

    pub fn clear(&mut self) {
        self.state_l = [(0.0, 0.0); PHASER_STAGES];
        self.state_r = [(0.0, 0.0); PHASER_STAGES];
        self.fb_l = 0.0;
        self.fb_r = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Non-linear & lo-fi effects
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Distortion {
    sr: f32,
    kind: DistortionKind,
    drive: f32,
    makeup: f32,
    mix: f32,
    pre: Biquad,
    tone: Biquad,
    dc: Biquad,
}

impl Distortion {
    pub fn new(sr: f32) -> Self {
        let mut d = Self {
            sr,
            kind: DistortionKind::Soft,
            drive: 1.0,
            makeup: 1.0,
            mix: 1.0,
            pre: Biquad::default(),
            tone: Biquad::default(),
            dc: Biquad::design(FilterKind::HighPass, sr, 30.0, 0.707, 0.0),
        };
        d.configure(DistortionKind::Soft, 12.0, 6_000.0, 1.0);
        d
    }

    pub fn configure(&mut self, kind: DistortionKind, drive_db: f32, tone_hz: f32, mix: f32) {
        self.kind = kind;
        let drive_db = drive_db.clamp(0.0, 48.0);
        self.drive = db_to_lin(drive_db);
        self.makeup = db_to_lin(-drive_db * 0.55);
        self.mix = mix.clamp(0.0, 1.0);
        // Remove rumble before the shaper so lows don't turn into mush.
        self.pre = Biquad::design(FilterKind::HighPass, self.sr, 90.0, 0.707, 0.0);
        self.tone = Biquad::design(
            FilterKind::LowPass,
            self.sr,
            tone_hz.clamp(500.0, 16_000.0),
            0.707,
            0.0,
        );
    }

    #[inline]
    fn shape(&self, x: f32) -> f32 {
        match self.kind {
            DistortionKind::Soft => x.tanh(),
            DistortionKind::Hard => x.clamp(-0.8, 0.8) * 1.25,
            DistortionKind::Fuzz => {
                // Asymmetric fuzz: different curvature on each half-wave.
                if x >= 0.0 {
                    1.0 - (-x * 1.5).exp()
                } else {
                    -(1.0 - (x * 0.8).exp()) * 0.9
                }
            }
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let driven = self.pre.process(x) * self.drive;
        let shaped = self.shape(driven);
        let y = self.dc.process(self.tone.process(shaped)) * self.makeup.max(0.12);
        x + (y - x) * self.mix
    }

    pub fn clear(&mut self) {
        self.pre.reset();
        self.tone.reset();
        self.dc.reset();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Bitcrusher {
    step: f32,
    hold: u32,
    counter: u32,
    held: f32,
    mix: f32,
}

impl Bitcrusher {
    pub fn new() -> Self {
        Self {
            step: 2.0 / 4096.0,
            hold: 1,
            counter: 0,
            held: 0.0,
            mix: 1.0,
        }
    }

    pub fn configure(&mut self, bits: f32, downsample: f32, mix: f32) {
        let bits = bits.clamp(2.0, 16.0);
        self.step = 2.0 / 2f32.powf(bits);
        self.hold = downsample.clamp(1.0, 64.0) as u32;
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.counter == 0 {
            self.held = (x / self.step).round() * self.step;
        }
        self.counter += 1;
        if self.counter >= self.hold {
            self.counter = 0;
        }
        x + (self.held - x) * self.mix
    }

    pub fn clear(&mut self) {
        self.counter = 0;
        self.held = 0.0;
    }
}

impl Default for Bitcrusher {
    fn default() -> Self {
        Self::new()
    }
}

/// Ring modulator — the classic metallic "robot" modulation.
#[derive(Debug, Clone, Copy)]
pub struct RingMod {
    sr: f32,
    phase: f32,
    inc: f32,
    depth: f32,
}

impl RingMod {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            phase: 0.0,
            inc: 50.0 / sr,
            depth: 1.0,
        }
    }

    pub fn configure(&mut self, freq_hz: f32, depth: f32) {
        self.inc = freq_hz.clamp(1.0, 2_000.0) / self.sr;
        self.depth = depth.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let m = (2.0 * PI * self.phase).sin();
        self.phase += self.inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        x * (1.0 - self.depth + self.depth * m)
    }
}

/// Band-limited "device" voices: radio, telephone, walkie-talkie, megaphone.
#[derive(Debug, Clone)]
pub struct BandFilter {
    sr: f32,
    hp: [Biquad; 2],
    lp: [Biquad; 2],
    peak: Biquad,
    drive: f32,
    out_gain: f32,
    crush: Bitcrusher,
    crush_on: bool,
    mix: f32,
}

impl BandFilter {
    pub fn new(sr: f32) -> Self {
        let mut b = Self {
            sr,
            hp: [Biquad::default(); 2],
            lp: [Biquad::default(); 2],
            peak: Biquad::default(),
            drive: 1.0,
            out_gain: 1.0,
            crush: Bitcrusher::new(),
            crush_on: false,
            mix: 1.0,
        };
        b.configure(BandMode::Radio, 1.0);
        b
    }

    pub fn configure(&mut self, mode: BandMode, mix: f32) {
        let sr = self.sr;
        // (hp Hz, lp Hz, peak Hz, peak Q, peak dB, drive dB, output dB, bitcrush bits)
        let (hp, lp, pk, pq, pdb, drive, out, bits) = match mode {
            BandMode::Radio => (350.0, 3_800.0, 1_800.0, 0.9, 3.0, 6.0, 1.0, 0.0),
            BandMode::Telephone => (320.0, 3_300.0, 1_100.0, 0.8, 4.0, 4.0, 2.0, 11.0),
            BandMode::WalkieTalkie => (500.0, 2_700.0, 1_500.0, 1.2, 6.0, 18.0, -1.0, 9.0),
            BandMode::Megaphone => (650.0, 4_500.0, 1_900.0, 1.6, 9.0, 14.0, -2.0, 0.0),
        };
        for f in self.hp.iter_mut() {
            f.set(Coeffs::new(FilterKind::HighPass, sr, hp, 0.707, 0.0));
        }
        for f in self.lp.iter_mut() {
            f.set(Coeffs::new(FilterKind::LowPass, sr, lp, 0.707, 0.0));
        }
        self.peak
            .set(Coeffs::new(FilterKind::Peak, sr, pk, pq, pdb));
        self.drive = db_to_lin(drive);
        // Band-limiting removes a lot of energy; compensate so the effect isn't quieter.
        self.out_gain = db_to_lin(out + 4.0) / self.drive.sqrt();
        self.crush_on = bits > 0.0;
        if self.crush_on {
            self.crush.configure(bits, 1.0, 1.0);
        }
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let mut y = x;
        for f in self.hp.iter_mut() {
            y = f.process(y);
        }
        y = self.peak.process(y);
        y = (y * self.drive).tanh();
        if self.crush_on {
            y = self.crush.process(y);
        }
        for f in self.lp.iter_mut() {
            y = f.process(y);
        }
        y *= self.out_gain;
        x + (y - x) * self.mix
    }

    pub fn clear(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
        self.lp.iter_mut().for_each(Biquad::reset);
        self.peak.reset();
        self.crush.clear();
    }
}

/// Stereo widener: Haas delay on the right channel plus mid/side width.
#[derive(Debug, Clone)]
pub struct StereoEnhancer {
    sr: f32,
    line: DelayLine,
    haas: f32,
    width: f32,
}

impl StereoEnhancer {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            line: DelayLine::new((0.05 * sr) as usize),
            haas: 0.012 * sr,
            width: 1.5,
        }
    }

    pub fn configure(&mut self, width: f32, haas_ms: f32) {
        self.width = width.clamp(0.0, 2.0);
        self.haas = (haas_ms.clamp(0.0, 30.0) * 0.001 * self.sr).max(1.0);
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.line.push(r);
        let r_delayed = self.line.tap(self.haas);
        let mid = 0.5 * (l + r_delayed);
        let side = 0.5 * (l - r_delayed) * self.width;
        (mid + side, mid - side)
    }

    pub fn clear(&mut self) {
        self.line.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    #[test]
    fn delay_line_taps_exact_and_fractional() {
        let mut d = DelayLine::new(100);
        for i in 0..50 {
            d.push(i as f32);
        }
        assert_eq!(d.tap_int(1), 49.0);
        assert_eq!(d.tap_int(10), 40.0);
        assert!((d.tap(2.5) - 47.5).abs() < 1e-6);
    }

    #[test]
    fn echo_repeats_impulse_at_delay_time() {
        let mut e = Echo::new(SR, 2_000.0);
        e.configure(250.0, 0.5, 1.0, 20_000.0);
        e.clear();
        let n = (SR * 0.8) as usize;
        let out: Vec<f32> = (0..n)
            .map(|i| e.process(if i == 0 { 1.0 } else { 0.0 }))
            .collect();
        let d = (0.25 * SR) as usize;
        assert!((out[d] - 1.0).abs() < 0.05, "first echo {}", out[d]);
        // Second repeat attenuated by the feedback.
        let second = out[2 * d - 3..2 * d + 3]
            .iter()
            .cloned()
            .fold(0.0f32, f32::max);
        assert!((second - 0.5).abs() < 0.08, "second echo {second}");
    }

    #[test]
    fn reverb_produces_decaying_tail() {
        let mut r = Reverb::new(SR);
        r.configure(0.7, 0.3, 1.0, 1.0, 10.0);
        let mut energy_early = 0.0;
        let mut energy_late = 0.0;
        for i in 0..(SR as usize * 3) {
            let (l, rr) = r.process(if i == 0 { 1.0 } else { 0.0 });
            let e = l * l + rr * rr;
            if i < SR as usize / 2 {
                energy_early += e;
            } else if i > SR as usize * 2 {
                energy_late += e;
            }
        }
        assert!(energy_early > 1e-4);
        assert!(energy_late < energy_early * 0.05);
    }

    #[test]
    fn ring_mod_full_depth_removes_carrier_dc() {
        let mut rm = RingMod::new(SR);
        rm.configure(100.0, 1.0);
        let sum: f32 = (0..48_000).map(|_| rm.process(1.0)).sum();
        assert!(sum.abs() < 5.0);
    }

    #[test]
    fn bitcrusher_quantises() {
        let mut b = Bitcrusher::new();
        b.configure(3.0, 1.0, 1.0);
        let step = 2.0 / 8.0;
        for x in [-0.9f32, -0.3, 0.1, 0.33, 0.8] {
            let y = b.process(x);
            assert!(((y / step).round() * step - y).abs() < 1e-6);
        }
    }

    #[test]
    fn telephone_band_removes_lows_and_highs() {
        let measure = |freq: f32| {
            let mut f = BandFilter::new(SR);
            f.configure(BandMode::Telephone, 1.0);
            let mut acc = 0.0;
            for i in 0..48_000 {
                let x = 0.05 * (2.0 * PI * freq * i as f32 / SR).sin();
                let y = f.process(x);
                if i > 24_000 {
                    acc += y * y;
                }
            }
            acc
        };
        let mid = measure(1_000.0);
        assert!(measure(80.0) < mid * 0.02);
        assert!(measure(9_000.0) < mid * 0.02);
    }

    #[test]
    fn all_effects_stay_finite_under_extreme_settings() {
        let mut ch = Chorus::new(SR);
        ch.configure(8.0, 10.0, 1.0);
        let mut fl = Flanger::new(SR);
        fl.configure(5.0, 10.0, 0.95, 1.0);
        let mut ph = Phaser::new(SR);
        ph.configure(8.0, 1.0, 0.9, 1.0);
        let mut pp = PingPongDelay::new(SR, 2_000.0);
        pp.configure(10.0, 0.9, 1.0, true);
        let mut di = Distortion::new(SR);
        di.configure(DistortionKind::Fuzz, 48.0, 500.0, 1.0);
        let mut st = StereoEnhancer::new(SR);
        st.configure(2.0, 30.0);
        for i in 0..96_000 {
            let x = if i % 1000 < 500 { 1.0 } else { -1.0 };
            let d = di.process(x);
            let (a, b) = ch.process(d, d);
            let (a, b) = fl.process(a, b);
            let (a, b) = ph.process(a, b);
            let (a, b) = pp.process(a, b);
            let (a, b) = st.process(a, b);
            assert!(a.is_finite() && b.is_finite());
            assert!(a.abs() < 50.0 && b.abs() < 50.0);
        }
    }

    #[test]
    fn toggle_reports_rising_edge_and_ramps() {
        let mut t = Toggle::new(SR, 10.0);
        assert!(t.is_off());
        assert!(t.set(true));
        let mut last = 0.0;
        for _ in 0..480 {
            last = t.tick();
        }
        assert_eq!(last, 1.0);
        assert!(!t.set(true));
        t.set(false);
        for _ in 0..480 {
            t.tick();
        }
        assert!(t.is_off());
    }
}

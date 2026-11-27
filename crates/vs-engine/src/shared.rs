//! Lock-free state shared between the audio threads and the rest of the application.
//!
//! Audio callbacks only ever perform relaxed atomic loads/stores on these structures.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};

/// `f32` stored in an `AtomicU32`.
#[derive(Debug, Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    #[inline]
    pub fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    #[inline]
    pub fn store(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed)
    }
    /// Store the maximum of the current and the new value.
    #[inline]
    pub fn store_max(&self, v: f32) {
        let mut cur = self.0.load(Ordering::Relaxed);
        while v > f32::from_bits(cur) {
            match self.0.compare_exchange_weak(
                cur,
                v.to_bits(),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(x) => cur = x,
            }
        }
    }
    /// Read the value and reset it to zero (used for peak meters).
    #[inline]
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0f32.to_bits(), Ordering::Relaxed))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputChannel {
    /// Average all channels.
    #[default]
    Mix,
    Left,
    Right,
}

impl InputChannel {
    pub fn to_u8(self) -> u8 {
        match self {
            InputChannel::Mix => 0,
            InputChannel::Left => 1,
            InputChannel::Right => 2,
        }
    }
}

/// Realtime-adjustable controls (written by the UI/hotkeys, read by the audio threads).
#[derive(Debug)]
pub struct Controls {
    pub input_gain_db: AtomicF32,
    pub mic_volume: AtomicF32,
    pub soundboard_volume: AtomicF32,
    pub output_volume: AtomicF32,
    pub monitor_volume: AtomicF32,
    pub muted: AtomicBool,
    pub ptt_enabled: AtomicBool,
    pub ptt_pressed: AtomicBool,
    pub monitor_enabled: AtomicBool,
    pub hear_soundboard: AtomicBool,
    pub input_channel: AtomicU8,
    pub feedback_protection: AtomicBool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            input_gain_db: AtomicF32::new(0.0),
            mic_volume: AtomicF32::new(1.0),
            soundboard_volume: AtomicF32::new(0.8),
            output_volume: AtomicF32::new(1.0),
            monitor_volume: AtomicF32::new(0.8),
            muted: AtomicBool::new(false),
            ptt_enabled: AtomicBool::new(false),
            ptt_pressed: AtomicBool::new(false),
            monitor_enabled: AtomicBool::new(false),
            hear_soundboard: AtomicBool::new(true),
            input_channel: AtomicU8::new(0),
            feedback_protection: AtomicBool::new(true),
        }
    }
}

impl Controls {
    /// True when the microphone should currently be heard (not muted, PTT held if enabled).
    #[inline]
    pub fn mic_open(&self) -> bool {
        !self.muted.load(Ordering::Relaxed)
            && (!self.ptt_enabled.load(Ordering::Relaxed)
                || self.ptt_pressed.load(Ordering::Relaxed))
    }
}

pub const MAX_VOICES: usize = 16;

/// Statistics and meters written by the audio threads.
#[derive(Debug, Default)]
pub struct Stats {
    pub input_peak: AtomicF32,
    pub input_rms: AtomicF32,
    pub output_peak: AtomicF32,
    pub output_rms: AtomicF32,
    pub monitor_peak: AtomicF32,
    pub vad: AtomicF32,
    pub voice_active: AtomicBool,
    pub gate_open: AtomicBool,
    pub compressor_gr_db: AtomicF32,
    pub limiter_gr_db: AtomicF32,
    pub agc_gain_db: AtomicF32,
    pub deesser_gr_db: AtomicF32,
    pub expander_gr_db: AtomicF32,
    pub dsp_load: AtomicF32,
    pub dsp_load_peak: AtomicF32,
    pub dsp_latency_frames: AtomicU32,
    pub input_callbacks: AtomicU64,
    pub input_burst_frames: AtomicU32,
    pub virtual_overruns: AtomicU64,
    pub monitor_overruns: AtomicU64,
    pub virtual_underruns: AtomicU64,
    pub monitor_underruns: AtomicU64,
    pub virtual_fill_frames: AtomicU32,
    pub monitor_fill_frames: AtomicU32,
    pub virtual_target_frames: AtomicU32,
    pub monitor_target_frames: AtomicU32,
    pub virtual_drift_ppm: AtomicF32,
    pub monitor_drift_ppm: AtomicF32,
    pub feedback_trips: AtomicU32,
    pub recording_progress: AtomicF32,
    pub playing: [AtomicU64; MAX_VOICES],
    pub playing_progress: [AtomicF32; MAX_VOICES],
    pub stream_errors: AtomicU32,
}

impl Stats {
    pub fn reset_counters(&self) {
        for a in [
            &self.virtual_overruns,
            &self.monitor_overruns,
            &self.virtual_underruns,
            &self.monitor_underruns,
            &self.input_callbacks,
        ] {
            a.store(0, Ordering::Relaxed);
        }
        self.dsp_load.store(0.0);
        self.dsp_load_peak.store(0.0);
        for p in &self.playing {
            p.store(0, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_f32_ops() {
        let a = AtomicF32::new(0.25);
        assert_eq!(a.load(), 0.25);
        a.store_max(0.1);
        assert_eq!(a.load(), 0.25);
        a.store_max(0.75);
        assert_eq!(a.take(), 0.75);
        assert_eq!(a.load(), 0.0);
    }

    #[test]
    fn mic_open_respects_mute_and_ptt() {
        let c = Controls::default();
        assert!(c.mic_open());
        c.ptt_enabled.store(true, Ordering::Relaxed);
        assert!(!c.mic_open());
        c.ptt_pressed.store(true, Ordering::Relaxed);
        assert!(c.mic_open());
        c.muted.store(true, Ordering::Relaxed);
        assert!(!c.mic_open());
    }
}

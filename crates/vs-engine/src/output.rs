//! Output-side pump: runs inside an output device callback, pulls 48 kHz stereo frames from the
//! lock-free ring and converts them to the device rate while compensating clock drift between the
//! microphone and the output device (adaptive resampling steered by the ring fill level).

use crate::shared::{AtomicF32, Stats};
use rtrb::Consumer;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use vs_dsp::resample::Resampler;
use vs_dsp::SAMPLE_RATE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Virtual,
    Monitor,
}

pub struct OutputPump {
    rx: Consumer<f32>,
    resampler: Resampler,
    device_rate: u32,
    margin: f32,
    max_margin: f32,
    fill_avg: f32,
    priming: bool,
    stats: Arc<Stats>,
    bus: Bus,
}

impl OutputPump {
    /// `margin_frames`: safety buffer (48 kHz frames) on top of the callback sizes.
    pub fn new(
        rx: Consumer<f32>,
        device_rate: u32,
        margin_frames: f32,
        stats: Arc<Stats>,
        bus: Bus,
    ) -> Self {
        Self {
            rx,
            resampler: Resampler::new(SAMPLE_RATE, device_rate, 2, 8_192),
            device_rate,
            margin: margin_frames,
            max_margin: margin_frames + 1_440.0,
            fill_avg: 0.0,
            priming: true,
            stats,
            bus,
        }
    }

    fn counters(&self) -> (&AtomicU64, &AtomicU32, &AtomicU32, &AtomicF32) {
        match self.bus {
            Bus::Virtual => (
                &self.stats.virtual_underruns,
                &self.stats.virtual_fill_frames,
                &self.stats.virtual_target_frames,
                &self.stats.virtual_drift_ppm,
            ),
            Bus::Monitor => (
                &self.stats.monitor_underruns,
                &self.stats.monitor_fill_frames,
                &self.stats.monitor_target_frames,
                &self.stats.monitor_drift_ppm,
            ),
        }
    }

    /// Fill an interleaved output buffer. `write(frame_index, left, right)` stores one frame in the
    /// device format.
    pub fn fill(&mut self, frames: usize, mut write: impl FnMut(usize, f32, f32)) {
        let avail = (self.rx.slots() / 2) as f32;
        let out48 = frames as f32 * SAMPLE_RATE as f32 / self.device_rate as f32;
        let in_burst = self.stats.input_burst_frames.load(Ordering::Relaxed) as f32;
        let target = in_burst.max(out48) + self.margin;
        {
            let (_, fill, tgt, _) = self.counters();
            fill.store(avail as u32, Ordering::Relaxed);
            tgt.store(target as u32, Ordering::Relaxed);
        }

        if self.priming {
            if avail < target {
                for i in 0..frames {
                    write(i, 0.0, 0.0);
                }
                return;
            }
            self.priming = false;
            self.fill_avg = avail;
        }

        // Large backlog (e.g. after the output device stalled): drop the excess at once.
        if avail > target * 3.0 + 2_400.0 {
            let drop = ((avail - target) as usize) * 2;
            if let Ok(chunk) = self.rx.read_chunk(drop.min(self.rx.slots())) {
                chunk.commit_all();
            }
            self.fill_avg = target;
        }

        // Proportional drift control on the smoothed fill level.
        self.fill_avg += ((self.rx.slots() / 2) as f32 - self.fill_avg) * 0.05;
        let err = (self.fill_avg - target) / target.max(1.0);
        let adjust = 1.0 + (err as f64 * 0.004).clamp(-0.004, 0.004);
        self.resampler.set_adjust(adjust);
        self.counters().3.store(((adjust - 1.0) * 1e6) as f32);

        let mut frame = [0.0f32; 2];
        for i in 0..frames {
            while !self.resampler.can_pop() {
                if self.rx.slots() >= 2 {
                    let l = self.rx.pop().unwrap_or(0.0);
                    let r = self.rx.pop().unwrap_or(0.0);
                    self.resampler.push(&[l, r]);
                } else {
                    // Underrun: output silence, re-prime with a slightly larger safety margin.
                    self.counters().0.fetch_add(1, Ordering::Relaxed);
                    self.margin = (self.margin + 48.0).min(self.max_margin);
                    self.priming = true;
                    for j in i..frames {
                        write(j, 0.0, 0.0);
                    }
                    return;
                }
            }
            self.resampler.pop(&mut frame);
            write(i, frame[0], frame[1]);
        }
    }

    pub fn margin_frames(&self) -> f32 {
        self.margin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simulate a microphone clock and an output clock that differ by `ppm`, with different
    /// callback sizes, and check the pump keeps the ring bounded without underruns.
    fn simulate(device_rate: u32, ppm: f64, in_block: usize, out_block: usize) -> (u64, u32) {
        let stats = Arc::new(Stats::default());
        let (mut tx, rx) = rtrb::RingBuffer::<f32>::new(96_000);
        let mut pump = OutputPump::new(rx, device_rate, 288.0, stats.clone(), Bus::Virtual);
        let in_rate = SAMPLE_RATE as f64;
        let out_rate = device_rate as f64 * (1.0 + ppm * 1e-6);
        let seconds = 60.0;
        let mut t_in = 0.0f64;
        let mut t_out = 0.0f64;
        let mut phase = 0.0f32;
        let mut max_fill = 0;
        while t_in < seconds {
            // Advance whichever clock is behind.
            if t_in <= t_out {
                for _ in 0..in_block {
                    phase += 440.0 / 48_000.0;
                    let v = (phase * std::f32::consts::TAU).sin() * 0.3;
                    let _ = tx.push(v);
                    let _ = tx.push(v);
                }
                stats
                    .input_burst_frames
                    .store(in_block as u32, Ordering::Relaxed);
                t_in += in_block as f64 / in_rate;
            } else {
                pump.fill(out_block, |_, _, _| {});
                t_out += out_block as f64 / out_rate;
                if t_out > 5.0 {
                    max_fill = max_fill.max(stats.virtual_fill_frames.load(Ordering::Relaxed));
                }
            }
        }
        (stats.virtual_underruns.load(Ordering::Relaxed), max_fill)
    }

    #[test]
    fn handles_clock_drift_without_underruns() {
        for ppm in [-300.0, -50.0, 0.0, 80.0, 300.0] {
            let (underruns, max_fill) = simulate(48_000, ppm, 480, 480);
            assert!(underruns <= 1, "ppm {ppm}: {underruns} underruns");
            assert!(max_fill < 2_400, "ppm {ppm}: fill grew to {max_fill}");
        }
    }

    #[test]
    fn handles_rate_conversion_and_mismatched_blocks() {
        let (underruns, max_fill) = simulate(44_100, 120.0, 441, 512);
        assert!(underruns <= 2, "{underruns} underruns");
        assert!(max_fill < 3_000, "fill {max_fill}");
        let (underruns, _) = simulate(96_000, -120.0, 256, 1_024);
        assert!(underruns <= 2, "{underruns} underruns");
    }

    #[test]
    fn primes_with_silence_until_buffer_ready() {
        let stats = Arc::new(Stats::default());
        let (mut tx, rx) = rtrb::RingBuffer::<f32>::new(10_000);
        let mut pump = OutputPump::new(rx, 48_000, 100.0, stats.clone(), Bus::Monitor);
        stats.input_burst_frames.store(128, Ordering::Relaxed);
        for _ in 0..50 {
            tx.push(1.0).unwrap();
            tx.push(1.0).unwrap();
        }
        let mut out = vec![9.0f32; 64];
        pump.fill(64, |i, l, _| out[i] = l);
        assert!(
            out.iter().all(|&v| v == 0.0),
            "must not start before target fill"
        );
        for _ in 0..1_000 {
            tx.push(1.0).unwrap();
            tx.push(1.0).unwrap();
        }
        pump.fill(64, |i, l, _| out[i] = l);
        assert!(out[63] > 0.99);
    }
}

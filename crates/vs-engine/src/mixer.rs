//! Real-time soundboard mixer and the command/return messages exchanged with the audio thread.

use crate::shared::{Stats, MAX_VOICES};
use crate::sound::SoundData;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use vs_dsp::DspParams;

/// Test recording buffers. Allocated by the control thread, filled by the audio thread (pushes stay
/// within the reserved capacity, so no reallocation happens there) and returned when full.
#[derive(Debug)]
pub struct Recording {
    /// Raw microphone (mono, 48 kHz, before any processing).
    pub raw: Vec<f32>,
    /// Processed voice (stereo interleaved, 48 kHz).
    pub processed: Vec<f32>,
    pub capacity_frames: usize,
}

impl Recording {
    pub fn new(seconds: f32) -> Self {
        let frames = (seconds.clamp(1.0, 30.0) * vs_dsp::SAMPLE_RATE as f32) as usize;
        Self {
            raw: Vec::with_capacity(frames),
            processed: Vec::with_capacity(frames * 2),
            capacity_frames: frames,
        }
    }

    pub fn is_full(&self) -> bool {
        self.raw.len() >= self.capacity_frames
    }
}

/// Messages sent to the audio thread (all variants are allocation-free to move and to drop on the
/// audio thread, except the `Arc`/`Box` payloads which are always sent back for disposal).
// Parameters travel by value on purpose: boxing them would mean freeing memory on the audio thread.
#[allow(clippy::large_enum_variant)]
pub enum RtCommand {
    SetParams(DspParams),
    PlaySound {
        key: u64,
        data: Arc<SoundData>,
        gain: f32,
        to_monitor: bool,
    },
    StopSound(u64),
    StopAllSounds,
    StartRecording(Box<Recording>),
    CancelRecording,
}

/// Objects returned from the audio thread so they are dropped (deallocated) elsewhere.
pub enum RtReturn {
    Sound(Arc<SoundData>),
    Recording(Box<Recording>),
    Cancelled(Box<Recording>),
}

const FADE_FRAMES: f32 = 480.0; // 10 ms

struct Voice {
    key: u64,
    data: Option<Arc<SoundData>>,
    pos: usize,
    gain: f32,
    to_monitor: bool,
    fade: f32,
    stopping: bool,
}

impl Voice {
    const fn empty() -> Self {
        Self {
            key: 0,
            data: None,
            pos: 0,
            gain: 1.0,
            to_monitor: true,
            fade: 1.0,
            stopping: false,
        }
    }
}

/// Fixed-size polyphonic clip player.
pub struct Mixer {
    voices: [Voice; MAX_VOICES],
    age: [u64; MAX_VOICES],
    counter: u64,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            voices: std::array::from_fn(|_| Voice::empty()),
            age: [0; MAX_VOICES],
            counter: 0,
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.data.is_some()).count()
    }

    /// Start a clip. If every voice is busy the oldest one is replaced; the displaced clip is
    /// returned so the caller can hand it back for disposal off the audio thread.
    pub fn play(
        &mut self,
        key: u64,
        data: Arc<SoundData>,
        gain: f32,
        to_monitor: bool,
    ) -> Option<Arc<SoundData>> {
        let slot = match self.voices.iter().position(|v| v.data.is_none()) {
            Some(i) => i,
            None => (0..MAX_VOICES).min_by_key(|&i| self.age[i]).unwrap_or(0),
        };
        self.counter += 1;
        self.age[slot] = self.counter;
        let v = &mut self.voices[slot];
        let old = v.data.replace(data);
        v.key = key;
        v.pos = 0;
        v.gain = gain.clamp(0.0, 4.0);
        v.to_monitor = to_monitor;
        v.fade = 1.0;
        v.stopping = false;
        old
    }

    pub fn stop(&mut self, key: u64) {
        for v in self.voices.iter_mut() {
            if v.data.is_some() && v.key == key {
                v.stopping = true;
            }
        }
    }

    pub fn stop_all(&mut self) {
        for v in self.voices.iter_mut() {
            if v.data.is_some() {
                v.stopping = true;
            }
        }
    }

    /// Mix all voices into the four buses (adds to existing content). Finished clips are passed to
    /// `retire` for disposal off the audio thread.
    pub fn mix(
        &mut self,
        virt: (&mut [f32], &mut [f32]),
        mon: (&mut [f32], &mut [f32]),
        stats: &Stats,
        mut retire: impl FnMut(Arc<SoundData>),
    ) {
        let (vl, vr) = virt;
        let (ml, mr) = mon;
        let n = vl.len();
        for (slot, v) in self.voices.iter_mut().enumerate() {
            let Some(data) = v.data.as_ref() else {
                stats.playing[slot].store(0, Ordering::Relaxed);
                continue;
            };
            let frames = data.frames();
            let s = &data.samples;
            let mut done = false;
            for i in 0..n {
                if v.pos >= frames {
                    done = true;
                    break;
                }
                if v.stopping {
                    v.fade -= 1.0 / FADE_FRAMES;
                    if v.fade <= 0.0 {
                        done = true;
                        break;
                    }
                }
                let g = v.gain * v.fade;
                let l = s[v.pos * 2] * g;
                let r = s[v.pos * 2 + 1] * g;
                vl[i] += l;
                vr[i] += r;
                if v.to_monitor {
                    ml[i] += l;
                    mr[i] += r;
                }
                v.pos += 1;
            }
            stats.playing[slot].store(if done { 0 } else { v.key }, Ordering::Relaxed);
            stats.playing_progress[slot].store(v.pos as f32 / frames.max(1) as f32);
            if done {
                if let Some(d) = v.data.take() {
                    retire(d);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(value: f32, frames: usize) -> Arc<SoundData> {
        Arc::new(SoundData {
            samples: vec![value; frames * 2],
        })
    }

    fn run(m: &mut Mixer, n: usize, stats: &Stats) -> (Vec<f32>, Vec<f32>, Vec<Arc<SoundData>>) {
        let (mut vl, mut vr, mut ml, mut mr) =
            (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        let mut retired = Vec::new();
        m.mix((&mut vl, &mut vr), (&mut ml, &mut mr), stats, |d| {
            retired.push(d)
        });
        (vl, ml, retired)
    }

    #[test]
    fn mixes_voices_with_gain_and_routing() {
        let stats = Stats::default();
        let mut m = Mixer::new();
        m.play(1, clip(0.25, 1000), 1.0, true);
        m.play(2, clip(0.5, 1000), 0.5, false);
        let (virt, mon, retired) = run(&mut m, 100, &stats);
        assert!((virt[10] - 0.5).abs() < 1e-6, "virtual bus gets both clips");
        assert!(
            (mon[10] - 0.25).abs() < 1e-6,
            "monitor gets only the monitored clip"
        );
        assert!(retired.is_empty());
        assert_eq!(m.active_voices(), 2);
    }

    #[test]
    fn finished_clips_are_retired_not_dropped() {
        let stats = Stats::default();
        let mut m = Mixer::new();
        let c = clip(0.1, 50);
        m.play(7, c.clone(), 1.0, true);
        let (_, _, retired) = run(&mut m, 100, &stats);
        assert_eq!(retired.len(), 1);
        assert!(Arc::ptr_eq(&retired[0], &c));
        assert_eq!(m.active_voices(), 0);
    }

    #[test]
    fn stop_fades_out_quickly() {
        let stats = Stats::default();
        let mut m = Mixer::new();
        m.play(3, clip(1.0, 48_000), 1.0, true);
        run(&mut m, 64, &stats);
        m.stop(3);
        let (virt, _, retired) = run(&mut m, 1_000, &stats);
        assert!(virt[0] > 0.9 && virt[0] <= 1.0);
        assert!(virt[999].abs() < 1e-6);
        assert_eq!(retired.len(), 1);
    }

    #[test]
    fn voice_stealing_returns_displaced_clip() {
        let mut m = Mixer::new();
        let first = clip(0.1, 10_000);
        m.play(100, first.clone(), 1.0, true);
        for k in 0..MAX_VOICES as u64 - 1 {
            assert!(m.play(k, clip(0.1, 10_000), 1.0, true).is_none());
        }
        let displaced = m
            .play(999, clip(0.2, 10), 1.0, true)
            .expect("oldest voice stolen");
        assert!(Arc::ptr_eq(&displaced, &first));
    }

    #[test]
    fn stop_all_clears_everything() {
        let stats = Stats::default();
        let mut m = Mixer::new();
        for k in 0..5 {
            m.play(k, clip(0.3, 48_000), 1.0, true);
        }
        m.stop_all();
        let (_, _, retired) = run(&mut m, 2_000, &stats);
        assert_eq!(retired.len(), 5);
        assert_eq!(m.active_voices(), 0);
        assert!(stats.playing.iter().all(|p| p.load(Ordering::Relaxed) == 0));
    }
}

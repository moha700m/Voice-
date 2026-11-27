//! Audio-thread core: runs inside the microphone input callback.
//!
//! Flow per callback: drain commands → (gain, channel select) → resample to 48 kHz → DSP chain in
//! 128-frame blocks → mute/PTT → soundboard mix → master limiter → push stereo frames into the
//! lock-free rings of the virtual-microphone and monitor outputs.
//!
//! Everything here is allocation free and lock free.

use crate::mixer::{Mixer, Recording, RtCommand, RtReturn};
use crate::shared::{Controls, Stats};
use rtrb::{Consumer, Producer};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use vs_dsp::dynamics::Limiter;
use vs_dsp::resample::Resampler;
use vs_dsp::util::{db_to_lin, time_coeff};
use vs_dsp::{DspChain, DspParams, SAMPLE_RATE};

pub const BLOCK: usize = 128;
const SR: f32 = SAMPLE_RATE as f32;

/// One-pole ramp for gains (avoids clicks when volumes or mute change).
#[derive(Clone, Copy)]
struct Ramp {
    value: f32,
    coeff: f32,
}

impl Ramp {
    fn new(v: f32, ms: f32) -> Self {
        Self {
            value: v,
            coeff: time_coeff(ms, SR),
        }
    }
    #[inline]
    fn next(&mut self, target: f32) -> f32 {
        self.value = target + (self.value - target) * self.coeff;
        if (self.value - target).abs() < 1e-6 {
            self.value = target;
        }
        self.value
    }
}

#[inline]
fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.9 {
        x
    } else {
        x.signum() * (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh())
    }
}

pub struct ProcessorIo {
    pub commands: Consumer<RtCommand>,
    pub returns: Producer<RtReturn>,
    pub virtual_out: Option<Producer<f32>>,
    pub monitor_out: Option<Producer<f32>>,
    pub scope: Producer<f32>,
}

pub struct Processor {
    resampler: Option<Resampler>,
    chain: DspChain,
    mixer: Mixer,
    io: ProcessorIo,
    controls: Arc<Controls>,
    stats: Arc<Stats>,
    block: [f32; BLOCK],
    pending: usize,
    l: [f32; BLOCK],
    r: [f32; BLOCK],
    svl: [f32; BLOCK],
    svr: [f32; BLOCK],
    sml: [f32; BLOCK],
    smr: [f32; BLOCK],
    master: Limiter,
    in_gain: Ramp,
    mic_gain: Ramp,
    mon_mic: Ramp,
    sb_gain: Ramp,
    sb_mon: Ramp,
    out_gain: Ramp,
    mon_gain: Ramp,
    recording: Option<Box<Recording>>,
    feedback_count: usize,
    produced: u32,
    burst_max: u32,
    in_peak: f32,
    in_sq: f64,
    in_n: usize,
    out_peak: f32,
    out_sq: f64,
    out_n: usize,
    load_avg: f32,
}

impl Processor {
    pub fn new(
        device_rate: u32,
        fft_size: usize,
        params: &DspParams,
        io: ProcessorIo,
        controls: Arc<Controls>,
        stats: Arc<Stats>,
    ) -> Self {
        let mut chain = DspChain::new(SR, fft_size);
        chain.set_params(params);
        let mut master = Limiter::new(SR, 1.0);
        master.set_ceiling_db(-0.3);
        Self {
            resampler: (device_rate != SAMPLE_RATE)
                .then(|| Resampler::new(device_rate, SAMPLE_RATE, 1, 16_384)),
            chain,
            mixer: Mixer::new(),
            io,
            controls: controls.clone(),
            stats,
            block: [0.0; BLOCK],
            pending: 0,
            l: [0.0; BLOCK],
            r: [0.0; BLOCK],
            svl: [0.0; BLOCK],
            svr: [0.0; BLOCK],
            sml: [0.0; BLOCK],
            smr: [0.0; BLOCK],
            master,
            // Start ramps at the current control values so nothing fades in at stream start.
            in_gain: Ramp::new(
                db_to_lin(controls.input_gain_db.load().clamp(-24.0, 24.0)),
                20.0,
            ),
            mic_gain: Ramp::new(0.0, 6.0),
            mon_mic: Ramp::new(0.0, 10.0),
            sb_gain: Ramp::new(controls.soundboard_volume.load().clamp(0.0, 2.0), 20.0),
            sb_mon: Ramp::new(1.0, 10.0),
            out_gain: Ramp::new(controls.output_volume.load().clamp(0.0, 2.0), 20.0),
            mon_gain: Ramp::new(controls.monitor_volume.load().clamp(0.0, 2.0), 20.0),
            recording: None,
            feedback_count: 0,
            produced: 0,
            burst_max: 0,
            in_peak: 0.0,
            in_sq: 0.0,
            in_n: 0,
            out_peak: 0.0,
            out_sq: 0.0,
            out_n: 0,
            load_avg: 0.0,
        }
    }

    /// Algorithmic latency of the processing (DSP + input resampler + master limiter), in 48 kHz
    /// frames.
    pub fn latency_frames(&self) -> usize {
        self.chain.latency()
            + self.master.latency()
            + self
                .resampler
                .as_ref()
                .map(|_| Resampler::latency_frames())
                .unwrap_or(0)
    }

    fn retire(returns: &mut Producer<RtReturn>, item: RtReturn) {
        if let Err(rtrb::PushError::Full(item)) = returns.push(item) {
            // Never deallocate on the audio thread: leak instead (only if the control thread
            // stopped draining, which does not happen in normal operation).
            std::mem::forget(item);
        }
    }

    /// Apply queued commands. Called at the start of every callback.
    pub fn begin(&mut self) {
        while let Ok(cmd) = self.io.commands.pop() {
            match cmd {
                RtCommand::SetParams(p) => self.chain.set_params(&p),
                RtCommand::PlaySound {
                    key,
                    data,
                    gain,
                    to_monitor,
                } => {
                    if let Some(old) = self.mixer.play(key, data, gain, to_monitor) {
                        Self::retire(&mut self.io.returns, RtReturn::Sound(old));
                    }
                }
                RtCommand::StopSound(key) => self.mixer.stop(key),
                RtCommand::StopAllSounds => self.mixer.stop_all(),
                RtCommand::StartRecording(rec) => {
                    if let Some(old) = self.recording.replace(rec) {
                        Self::retire(&mut self.io.returns, RtReturn::Cancelled(old));
                    }
                }
                RtCommand::CancelRecording => {
                    if let Some(old) = self.recording.take() {
                        Self::retire(&mut self.io.returns, RtReturn::Cancelled(old));
                    }
                    self.stats.recording_progress.store(0.0);
                }
            }
        }
        self.produced = 0;
    }

    /// Feed one input sample at the device rate.
    #[inline]
    pub fn push(&mut self, x: f32) {
        let g = self.in_gain.next(db_to_lin(
            self.controls.input_gain_db.load().clamp(-24.0, 24.0),
        ));
        let x = x * g;
        match self.resampler.as_mut() {
            None => self.push48(x),
            Some(_) => {
                // Split borrow: take the resampler out temporarily.
                let mut rs = self.resampler.take().unwrap();
                rs.push(&[x]);
                let mut o = [0.0f32];
                while rs.can_pop() {
                    rs.pop(&mut o);
                    self.push48(o[0]);
                }
                self.resampler = Some(rs);
            }
        }
    }

    #[inline]
    fn push48(&mut self, x: f32) {
        self.block[self.pending] = x;
        self.pending += 1;
        if self.pending == BLOCK {
            self.process_block(BLOCK);
            self.pending = 0;
        }
    }

    /// Finish the callback: flush the partial block (no added latency) and publish statistics.
    /// `callback_secs` is the real-time duration of the callback's audio, `elapsed_secs` the time
    /// it took to process.
    pub fn end(&mut self, callback_secs: f64, elapsed_secs: f64) {
        if self.pending > 0 {
            let n = self.pending;
            self.process_block(n);
            self.pending = 0;
        }
        let s = &self.stats;
        s.input_callbacks.fetch_add(1, Ordering::Relaxed);
        self.burst_max = self.burst_max.max(self.produced);
        s.input_burst_frames
            .store(self.produced.max(1), Ordering::Relaxed);
        if self.in_n > 0 {
            s.input_peak.store_max(self.in_peak);
            s.input_rms
                .store((self.in_sq / self.in_n as f64).sqrt() as f32);
            s.output_peak.store_max(self.out_peak);
            s.output_rms
                .store((self.out_sq / self.out_n.max(1) as f64).sqrt() as f32);
        }
        self.in_peak = 0.0;
        self.in_sq = 0.0;
        self.in_n = 0;
        self.out_peak = 0.0;
        self.out_sq = 0.0;
        self.out_n = 0;
        let t = self.chain.telemetry();
        s.vad.store(t.vad);
        s.voice_active.store(t.voice_active, Ordering::Relaxed);
        s.gate_open.store(t.gate_open, Ordering::Relaxed);
        s.compressor_gr_db.store(t.compressor_gr_db);
        s.limiter_gr_db
            .store(t.limiter_gr_db.min(self.master.gain_reduction_db()));
        s.agc_gain_db.store(t.agc_gain_db);
        s.deesser_gr_db.store(t.deesser_gr_db);
        s.expander_gr_db.store(t.expander_gr_db);
        s.dsp_latency_frames
            .store(self.latency_frames() as u32, Ordering::Relaxed);
        if callback_secs > 0.0 {
            let load = (elapsed_secs / callback_secs) as f32;
            self.load_avg = 0.95 * self.load_avg + 0.05 * load;
            s.dsp_load.store(self.load_avg);
            s.dsp_load_peak.store_max(load);
        }
    }

    fn process_block(&mut self, n: usize) {
        self.produced += n as u32;
        let input = &self.block[..n];
        for &v in input {
            self.in_peak = self.in_peak.max(v.abs());
            self.in_sq += (v * v) as f64;
        }
        self.in_n += n;
        let block_peak = vs_dsp::meter::peak(input);

        self.chain
            .process(input, &mut self.l[..n], &mut self.r[..n]);

        // Test recording (before/after).
        if let Some(rec) = self.recording.as_mut() {
            for i in 0..n {
                if rec.raw.len() >= rec.capacity_frames {
                    break;
                }
                rec.raw.push(self.block[i]);
                rec.processed.push(self.l[i]);
                rec.processed.push(self.r[i]);
            }
            self.stats
                .recording_progress
                .store(rec.raw.len() as f32 / rec.capacity_frames.max(1) as f32);
            if rec.is_full() {
                let rec = self.recording.take().unwrap();
                Self::retire(&mut self.io.returns, RtReturn::Recording(rec));
            }
        }

        // Soundboard.
        for b in [&mut self.svl, &mut self.svr, &mut self.sml, &mut self.smr] {
            b[..n].fill(0.0);
        }
        let returns = &mut self.io.returns;
        self.mixer.mix(
            (&mut self.svl[..n], &mut self.svr[..n]),
            (&mut self.sml[..n], &mut self.smr[..n]),
            &self.stats,
            |d| Self::retire(returns, RtReturn::Sound(d)),
        );

        let c = &self.controls;
        let mic_target = if c.mic_open() {
            c.mic_volume.load().clamp(0.0, 2.0)
        } else {
            0.0
        };
        let mut monitor_on = c.monitor_enabled.load(Ordering::Relaxed);
        let sb_target = c.soundboard_volume.load().clamp(0.0, 2.0);
        let sb_mon_target = if c.hear_soundboard.load(Ordering::Relaxed) {
            1.0
        } else {
            0.0
        };
        let out_target = c.output_volume.load().clamp(0.0, 2.0);
        let mon_target = c.monitor_volume.load().clamp(0.0, 2.0);

        // Feedback protection: sustained near-clipping input while monitoring ⇒ mute monitor.
        if monitor_on && c.feedback_protection.load(Ordering::Relaxed) {
            if block_peak > 0.9 {
                self.feedback_count += n;
            } else {
                self.feedback_count = self.feedback_count.saturating_sub(n / 2);
            }
            if self.feedback_count > (0.6 * SR) as usize {
                c.monitor_enabled.store(false, Ordering::Relaxed);
                self.stats.feedback_trips.fetch_add(1, Ordering::Relaxed);
                self.feedback_count = 0;
                monitor_on = false;
            }
        } else {
            self.feedback_count = 0;
        }

        for i in 0..n {
            let mg = self.mic_gain.next(mic_target);
            let mm = self.mon_mic.next(if monitor_on { 1.0 } else { 0.0 });
            let sg = self.sb_gain.next(sb_target);
            let sm = self.sb_mon.next(sb_mon_target);
            let og = self.out_gain.next(out_target);
            let mon = self.mon_gain.next(mon_target);

            let vl = (self.l[i] * mg + self.svl[i] * sg) * og;
            let vr = (self.r[i] * mg + self.svr[i] * sg) * og;
            let (vl, vr) = self.master.process(vl, vr);
            if let Some(tx) = self.io.virtual_out.as_mut() {
                if tx.slots() >= 2 {
                    let _ = tx.push(vl);
                    let _ = tx.push(vr);
                } else {
                    self.stats.virtual_overruns.fetch_add(1, Ordering::Relaxed);
                }
            }
            if let Some(tx) = self.io.monitor_out.as_mut() {
                let ml = soft_clip((self.l[i] * mg * mm + self.sml[i] * sg * sm) * mon);
                let mr = soft_clip((self.r[i] * mg * mm + self.smr[i] * sg * sm) * mon);
                if tx.slots() >= 2 {
                    let _ = tx.push(ml);
                    let _ = tx.push(mr);
                } else {
                    self.stats.monitor_overruns.fetch_add(1, Ordering::Relaxed);
                }
            }
            let m = 0.5 * (vl + vr);
            self.out_peak = self.out_peak.max(m.abs());
            self.out_sq += (m * m) as f64;
            let _ = self.io.scope.push(m);
        }
        self.out_n += n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::SoundData;
    use rtrb::RingBuffer;

    struct Rig {
        p: Processor,
        cmd: Producer<RtCommand>,
        ret: Consumer<RtReturn>,
        virt: Consumer<f32>,
        mon: Consumer<f32>,
        controls: Arc<Controls>,
        stats: Arc<Stats>,
    }

    fn rig(device_rate: u32, params: DspParams) -> Rig {
        let (cmd, cmd_rx) = RingBuffer::new(64);
        let (ret_tx, ret) = RingBuffer::new(64);
        let (vtx, virt) = RingBuffer::new(1 << 20);
        let (mtx, mon) = RingBuffer::new(1 << 20);
        let (stx, _srx) = RingBuffer::new(1 << 16);
        let controls = Arc::new(Controls::default());
        let stats = Arc::new(Stats::default());
        let p = Processor::new(
            device_rate,
            1024,
            &params,
            ProcessorIo {
                commands: cmd_rx,
                returns: ret_tx,
                virtual_out: Some(vtx),
                monitor_out: Some(mtx),
                scope: stx,
            },
            controls.clone(),
            stats.clone(),
        );
        Rig {
            p,
            cmd,
            ret,
            virt,
            mon,
            controls,
            stats,
        }
    }

    fn clean_params() -> DspParams {
        let mut p = DspParams::default();
        p.voice_enabled = false;
        p.mic.noise.mode = vs_dsp::NoiseMode::Off;
        p.mic.hpf.enabled = false;
        p.mic.expander.enabled = false;
        p.mic.compressor.enabled = false;
        p.mic.limiter.enabled = false;
        p
    }

    /// Run `seconds` of a sine through the processor in callbacks of `block` frames.
    fn feed(r: &mut Rig, rate: u32, seconds: f32, amp: f32, block: usize) {
        let n = (rate as f32 * seconds) as usize;
        let mut i = 0;
        while i < n {
            r.p.begin();
            for k in 0..block.min(n - i) {
                let t = (i + k) as f32 / rate as f32;
                r.p.push(amp * (2.0 * std::f32::consts::PI * 300.0 * t).sin());
            }
            r.p.end(block as f64 / rate as f64, 0.0);
            i += block;
        }
    }

    fn drain(c: &mut Consumer<f32>) -> Vec<f32> {
        let n = c.slots();
        let chunk = c.read_chunk(n).unwrap();
        let (a, b) = chunk.as_slices();
        let v = [a, b].concat();
        chunk.commit_all();
        v
    }

    fn peak(v: &[f32]) -> f32 {
        v.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    #[test]
    fn microphone_reaches_virtual_output_and_monitor_when_enabled() {
        let mut r = rig(48_000, clean_params());
        feed(&mut r, 48_000, 0.5, 0.5, 480);
        let v = drain(&mut r.virt);
        assert_eq!(v.len(), 48_000, "0.5 s stereo at 48 kHz");
        assert!((peak(&v[24_000..]) - 0.5).abs() < 0.02);
        // Monitoring is off by default: only silence on the monitor bus.
        assert!(peak(&drain(&mut r.mon)) < 1e-4);
        r.controls.monitor_enabled.store(true, Ordering::Relaxed);
        feed(&mut r, 48_000, 0.5, 0.5, 480);
        assert!(peak(&drain(&mut r.mon)[24_000..]) > 0.3);
    }

    #[test]
    fn converts_44k1_microphones_to_48k() {
        let mut r = rig(44_100, clean_params());
        feed(&mut r, 44_100, 1.0, 0.3, 441);
        let v = drain(&mut r.virt);
        let frames = v.len() / 2;
        assert!((frames as i64 - 48_000).abs() < 40, "frames {frames}");
        assert!((peak(&v[20_000..]) - 0.3).abs() < 0.02);
    }

    #[test]
    fn mute_and_push_to_talk_silence_the_voice_but_not_the_soundboard() {
        let mut r = rig(48_000, clean_params());
        r.controls.muted.store(true, Ordering::Relaxed);
        feed(&mut r, 48_000, 0.3, 0.5, 480);
        assert!(peak(&drain(&mut r.virt)[4_800..]) < 1e-4);

        r.controls.muted.store(false, Ordering::Relaxed);
        r.controls.ptt_enabled.store(true, Ordering::Relaxed);
        feed(&mut r, 48_000, 0.3, 0.5, 480);
        assert!(peak(&drain(&mut r.virt)[4_800..]) < 1e-4, "PTT not held");
        r.controls.ptt_pressed.store(true, Ordering::Relaxed);
        feed(&mut r, 48_000, 0.3, 0.5, 480);
        assert!(peak(&drain(&mut r.virt)[4_800..]) > 0.45, "PTT held");

        // Soundboard still plays while muted (so others hear the effect).
        r.controls.muted.store(true, Ordering::Relaxed);
        r.controls.soundboard_volume.store(1.0);
        let clip = Arc::new(SoundData {
            samples: vec![0.25; 48_000 * 2],
        });
        r.cmd
            .push(RtCommand::PlaySound {
                key: 9,
                data: clip,
                gain: 1.0,
                to_monitor: true,
            })
            .ok()
            .unwrap();
        feed(&mut r, 48_000, 0.2, 0.0, 480);
        let v = drain(&mut r.virt);
        assert!((peak(&v[4_800..]) - 0.25).abs() < 0.01);
        assert!(r
            .stats
            .playing
            .iter()
            .any(|p| p.load(Ordering::Relaxed) == 9));
    }

    #[test]
    fn soundboard_volume_and_monitor_routing() {
        let mut r = rig(48_000, clean_params());
        r.controls.soundboard_volume.store(0.5);
        r.controls.hear_soundboard.store(false, Ordering::Relaxed);
        let clip = Arc::new(SoundData {
            samples: vec![0.4; 24_000 * 2],
        });
        r.cmd
            .push(RtCommand::PlaySound {
                key: 1,
                data: clip,
                gain: 1.0,
                to_monitor: true,
            })
            .ok()
            .unwrap();
        feed(&mut r, 48_000, 0.2, 0.0, 480);
        assert!((peak(&drain(&mut r.virt)[9_600..]) - 0.2).abs() < 0.01);
        assert!(
            peak(&drain(&mut r.mon)[9_600..]) < 1e-3,
            "hear-soundboard off"
        );
        // Clip finishes and is handed back for disposal off the audio thread.
        feed(&mut r, 48_000, 0.5, 0.0, 480);
        assert!(matches!(r.ret.pop(), Ok(RtReturn::Sound(_))));
    }

    #[test]
    fn recording_captures_before_and_after() {
        let mut params = clean_params();
        params.voice_enabled = true;
        params.voice = vs_dsp::presets::builtin("telephone").unwrap().voice;
        let mut r = rig(48_000, params);
        r.cmd
            .push(RtCommand::StartRecording(Box::new(Recording::new(1.0))))
            .ok()
            .unwrap();
        feed(&mut r, 48_000, 1.2, 0.5, 480);
        let Ok(RtReturn::Recording(rec)) = r.ret.pop() else {
            panic!("recording not returned");
        };
        assert_eq!(rec.raw.len(), 48_000);
        assert_eq!(rec.processed.len(), 96_000);
        // The telephone filter changes the signal: before and after differ.
        let diff: f32 = rec.raw[24_000..30_000]
            .iter()
            .zip(rec.processed[48_000..].iter().step_by(2))
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(diff > 10.0);
        assert!((r.stats.recording_progress.load() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn feedback_protection_disables_monitoring_on_sustained_clipping() {
        let mut r = rig(48_000, clean_params());
        r.controls.monitor_enabled.store(true, Ordering::Relaxed);
        feed(&mut r, 48_000, 1.5, 0.99, 480);
        assert!(!r.controls.monitor_enabled.load(Ordering::Relaxed));
        assert_eq!(r.stats.feedback_trips.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn master_limiter_protects_virtual_output() {
        let mut r = rig(48_000, clean_params());
        r.controls.output_volume.store(2.0);
        r.controls.mic_volume.store(2.0);
        feed(&mut r, 48_000, 0.5, 0.9, 480);
        let v = drain(&mut r.virt);
        assert!(peak(&v) <= vs_dsp::util::db_to_lin(-0.3) + 1e-5);
    }

    #[test]
    fn params_update_applies_on_audio_thread() {
        let mut r = rig(48_000, clean_params());
        feed(&mut r, 48_000, 0.2, 0.3, 480);
        let base = drain(&mut r.virt);
        let mut p = clean_params();
        p.voice_enabled = true;
        p.voice.output_gain_db = -12.0;
        r.cmd.push(RtCommand::SetParams(p)).ok().unwrap();
        feed(&mut r, 48_000, 0.5, 0.3, 480);
        let after = drain(&mut r.virt);
        assert!(peak(&after[30_000..]) < peak(&base[4_000..]) * 0.3);
    }
}

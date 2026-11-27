//! Background threads: UI meter stream (≈30 Hz) and device hot-plug watcher.
//!
//! Only visualisation data (levels, a decimated waveform and spectrum bands) is sent to the UI.
//! Audio itself never leaves the native engine.

use crate::core::Core;
use serde::Serialize;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use vs_engine::vs_dsp::meter::SpectrumAnalyzer;
use vs_engine::{list_devices, EngineState, MAX_VOICES};

const WAVE_POINTS: usize = 96;
const BANDS: usize = 40;
const FFT: usize = 2048;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Playing {
    id: String,
    progress: f32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MeterFrame {
    running: bool,
    input_peak: f32,
    input_rms: f32,
    output_peak: f32,
    output_rms: f32,
    vad: f32,
    voice_active: bool,
    compressor_gr_db: f32,
    limiter_gr_db: f32,
    agc_gain_db: f32,
    dsp_load: f32,
    latency_ms: f32,
    mic_open: bool,
    ptt_pressed: bool,
    recording: f32,
    /// Min/max pairs of the most recent output audio (2 × WAVE_POINTS values in -1..1).
    waveform: Vec<f32>,
    /// Spectrum band levels 0..1.
    spectrum: Vec<f32>,
    playing: Vec<Playing>,
}

pub fn spawn_meters(core: Arc<Core>) {
    std::thread::Builder::new()
        .name("vs-meters".into())
        .spawn(move || {
            let mut analyzer = SpectrumAnalyzer::new(FFT, BANDS, 48_000.0);
            let mut scope: Vec<f32> = Vec::with_capacity(48_000);
            let mut bands = vec![0.0f32; BANDS];
            let mut idle_ticks = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(33));
                let running = core.engine.status().state == EngineState::Running;
                if !running {
                    // While stopped only send an occasional frame so the UI resets its meters.
                    idle_ticks += 1;
                    if idle_ticks % 15 != 1 {
                        continue;
                    }
                    scope.clear();
                } else {
                    idle_ticks = 0;
                }
                core.engine.read_scope(&mut scope, FFT);
                let s = core.engine.stats();
                let c = core.engine.controls();

                let mut waveform = Vec::with_capacity(WAVE_POINTS * 2);
                let n = scope.len().min(FFT);
                let src = &scope[scope.len() - n..];
                let per = (n / WAVE_POINTS).max(1);
                for i in 0..WAVE_POINTS {
                    let chunk = src.get(i * per..((i + 1) * per).min(n)).unwrap_or(&[]);
                    let (mut lo, mut hi) = (0.0f32, 0.0f32);
                    for &v in chunk {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                    waveform.push(lo);
                    waveform.push(hi);
                }
                if n >= 256 {
                    analyzer.analyze(src, &mut bands);
                } else {
                    bands.fill(0.0);
                }
                let mut playing = Vec::new();
                for i in 0..MAX_VOICES {
                    let key = s.playing[i].load(Ordering::Relaxed);
                    if key != 0 {
                        if let Some(id) = core.sound_id_for_key(key) {
                            playing.push(Playing {
                                id,
                                progress: s.playing_progress[i].load(),
                            });
                        }
                    }
                }
                let frame = MeterFrame {
                    running,
                    input_peak: s.input_peak.take(),
                    input_rms: if running { s.input_rms.load() } else { 0.0 },
                    output_peak: s.output_peak.take(),
                    output_rms: if running { s.output_rms.load() } else { 0.0 },
                    vad: s.vad.load(),
                    voice_active: s.voice_active.load(Ordering::Relaxed),
                    compressor_gr_db: s.compressor_gr_db.load(),
                    limiter_gr_db: s.limiter_gr_db.load(),
                    agc_gain_db: s.agc_gain_db.load(),
                    dsp_load: s.dsp_load.load(),
                    latency_ms: core.engine.latency_ms(),
                    mic_open: c.mic_open(),
                    ptt_pressed: c.ptt_pressed.load(Ordering::Relaxed),
                    recording: s.recording_progress.load(),
                    waveform,
                    spectrum: bands.clone(),
                    playing,
                };
                core.emit("meters", json!(frame));
            }
        })
        .expect("spawn meter thread");
}

/// Poll the device list and notify the UI when devices are plugged in or removed.
pub fn spawn_device_watcher(core: Arc<Core>) {
    std::thread::Builder::new()
        .name("vs-devices".into())
        .spawn(move || {
            let signature = |l: &vs_engine::DeviceList| {
                let mut v: Vec<String> = l
                    .inputs
                    .iter()
                    .map(|d| format!("i:{}:{}:{}", d.id, d.name, d.is_default))
                    .chain(
                        l.outputs
                            .iter()
                            .map(|d| format!("o:{}:{}:{}", d.id, d.name, d.is_default)),
                    )
                    .collect();
                v.sort();
                v
            };
            let mut last = signature(&list_devices());
            loop {
                std::thread::sleep(Duration::from_secs(3));
                let list = list_devices();
                let sig = signature(&list);
                if sig != last {
                    last = sig;
                    core.emit("devices-changed", json!(list));
                }
            }
        })
        .expect("spawn device watcher");
}

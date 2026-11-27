//! Live smoke test of the real streaming path (cpal devices, callbacks, rings, soundboard,
//! recording, stop). Uses the system default devices unless names are given.
//!
//! ```text
//! cargo run -p vs-engine --example live_smoke -- [--input NAME] [--virtual NAME] [--monitor NAME] [--seconds N]
//! ```

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use vs_engine::vs_dsp::{presets, DspParams};
use vs_engine::{AudioEngine, DeviceRef, EngineConfig, EngineEvent, SoundData};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let named = |n: Option<String>| {
        n.map(|name| DeviceRef {
            id: String::new(),
            name,
        })
    };
    let seconds: u64 = get("--seconds").and_then(|s| s.parse().ok()).unwrap_or(4);

    let engine = AudioEngine::new(|e| match e {
        EngineEvent::Status(s) => println!("[event] status {:?} {:?}", s.state, s.message),
        other => println!("[event] {other:?}"),
    });
    let mut params = DspParams::default();
    let preset = get("--preset").unwrap_or_else(|| "deep".into());
    params.voice = presets::builtin(&preset).expect("unknown preset").voice;
    params.mic.noise.mode = match get("--noise").as_deref() {
        Some("off") => vs_engine::vs_dsp::NoiseMode::Off,
        Some("low") => vs_engine::vs_dsp::NoiseMode::Low,
        Some("strong") => vs_engine::vs_dsp::NoiseMode::Strong,
        _ => vs_engine::vs_dsp::NoiseMode::Medium,
    };
    engine.set_params(params);
    if args.iter().any(|a| a == "--no-soundboard") {
        // Skip the test tone so the recorded output contains only the processed voice.
    }
    let cfg = EngineConfig {
        input: named(get("--input")),
        virtual_output: named(get("--virtual")),
        monitor_output: named(get("--monitor")),
        monitor_stream: true,
        ..Default::default()
    };
    match engine.start(cfg) {
        Ok(st) => println!(
            "started: input={:?} virtual={:?} monitor={:?} issues={:?}",
            st.input.map(|i| (
                i.device_name,
                i.sample_rate,
                i.channels,
                i.sample_format,
                i.buffer_frames
            )),
            st.virtual_output.map(|i| (i.device_name, i.sample_rate)),
            st.monitor.map(|i| (i.device_name, i.sample_rate)),
            st.issues.iter().map(|i| i.code).collect::<Vec<_>>()
        ),
        Err(e) => {
            eprintln!("start failed: {e}");
            std::process::exit(1);
        }
    }
    // A 1 s 440 Hz soundboard clip mixed into the virtual microphone.
    let tone: Vec<f32> = (0..48_000)
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin())
        .collect();
    if !args.iter().any(|a| a == "--no-soundboard") {
        engine.play_sound(42, Arc::new(SoundData::from_mono_48k(&tone)), 1.0, true);
    }
    engine.start_recording(1.0).expect("recording");
    let s = engine.stats();
    for sec in 0..seconds {
        std::thread::sleep(Duration::from_secs(1));
        println!(
            "t={}s callbacks={} in_peak={:.3} out_peak={:.3} dsp_load={:.1}% latency={:.1}ms virt_fill={} mon_fill={} underruns={}/{} overruns={}/{} playing={:?} rec={:.0}%",
            sec + 1,
            s.input_callbacks.load(Ordering::Relaxed),
            s.input_peak.take(),
            s.output_peak.take(),
            s.dsp_load.load() * 100.0,
            engine.latency_ms(),
            s.virtual_fill_frames.load(Ordering::Relaxed),
            s.monitor_fill_frames.load(Ordering::Relaxed),
            s.virtual_underruns.load(Ordering::Relaxed),
            s.monitor_underruns.load(Ordering::Relaxed),
            s.virtual_overruns.load(Ordering::Relaxed),
            s.monitor_overruns.load(Ordering::Relaxed),
            s.playing.iter().map(|p| p.load(Ordering::Relaxed)).filter(|&k| k != 0).collect::<Vec<_>>(),
            s.recording_progress.load() * 100.0
        );
    }
    let rec = engine.last_recording();
    println!(
        "recording: {:?}",
        rec.map(|(b, a)| (b.duration_secs(), a.duration_secs(), a.peak()))
    );
    let mut scope = Vec::new();
    engine.read_scope(&mut scope, 4_800);
    println!("scope samples: {}", scope.len());
    let st = engine.stop();
    println!("stopped: {:?}", st.state);
}

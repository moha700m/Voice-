//! Offline processing: run an audio file through the exact same DSP chain the app uses.
//!
//! ```text
//! cargo run --release -p vs-engine --example process_file -- input.wav output.wav --preset deep --noise strong
//! ```
//! Presets: any built-in id (natural, deep, very_deep, female, male, child, robot, alien, monster,
//! demon, radio, telephone, walkie_talkie, megaphone, helium, chipmunk, anime, electronic,
//! narrator, gaming). Noise: off | low | medium | strong.

use std::path::PathBuf;
use vs_engine::sound::{decode_file, write_wav};
use vs_engine::vs_dsp::{presets, DspChain, DspParams, NoiseMode, SAMPLE_RATE};
use vs_engine::SoundData;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: process_file <input> <output.wav> [--preset ID] [--noise off|low|medium|strong]");
        std::process::exit(2);
    }
    let input = PathBuf::from(&args[0]);
    let output = PathBuf::from(&args[1]);
    let mut preset = "natural".to_string();
    let mut noise = NoiseMode::Medium;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => {
                preset = args.get(i + 1).cloned().unwrap_or_default();
                i += 1;
            }
            "--noise" => {
                noise = match args.get(i + 1).map(String::as_str) {
                    Some("off") => NoiseMode::Off,
                    Some("low") => NoiseMode::Low,
                    Some("strong") => NoiseMode::Strong,
                    _ => NoiseMode::Medium,
                };
                i += 1;
            }
            other => eprintln!("ignoring argument {other}"),
        }
        i += 1;
    }
    let Some(p) = presets::builtin(&preset) else {
        eprintln!("unknown preset '{preset}'");
        std::process::exit(2);
    };
    let clip = decode_file(&input).unwrap_or_else(|e| {
        eprintln!("cannot decode {}: {e}", input.display());
        std::process::exit(1);
    });
    let mono: Vec<f32> = clip
        .samples
        .chunks(2)
        .map(|f| 0.5 * (f[0] + f[1]))
        .collect();
    let mut params = DspParams {
        voice: p.voice,
        ..Default::default()
    };
    params.mic.noise.mode = noise;
    let mut chain = DspChain::new(SAMPLE_RATE as f32, 1024);
    chain.set_params(&params);
    let mut out = Vec::with_capacity(mono.len() * 2);
    let mut l = vec![0.0; 256];
    let mut r = vec![0.0; 256];
    let t0 = std::time::Instant::now();
    for block in mono.chunks(256) {
        let n = block.len();
        chain.process(block, &mut l[..n], &mut r[..n]);
        for k in 0..n {
            out.push(l[k]);
            out.push(r[k]);
        }
    }
    let secs = mono.len() as f64 / SAMPLE_RATE as f64;
    write_wav(&output, &SoundData { samples: out }).expect("write output");
    println!(
        "processed {secs:.1}s with preset '{preset}' and noise {noise:?} in {:.2}s ({:.0}x real time); latency {:.1} ms",
        t0.elapsed().as_secs_f64(),
        secs / t0.elapsed().as_secs_f64(),
        chain.latency() as f64 * 1000.0 / SAMPLE_RATE as f64
    );
}

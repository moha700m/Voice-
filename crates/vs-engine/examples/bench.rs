//! CPU benchmark of the full voice chain for every preset (real-time factor, single core).
//!
//! `cargo run --release -p vs-engine --example bench`

use vs_engine::vs_dsp::{presets, testsig, DspChain, DspParams, NoiseMode, SAMPLE_RATE};

fn main() {
    let seconds = 20.0;
    let n = (SAMPLE_RATE as f32 * seconds) as usize;
    let speech = testsig::speech(n, 130.0, 0.4);
    let noise = testsig::pink_noise(n, -45.0, 1);
    let input: Vec<f32> = speech.iter().zip(&noise).map(|(a, b)| a + b).collect();
    let mut l = vec![0.0; 480];
    let mut r = vec![0.0; 480];
    println!(
        "{:<14} {:>10} {:>12} {:>10}",
        "preset", "x realtime", "CPU % core", "latency"
    );
    for p in presets::builtin_presets() {
        let mut params = DspParams {
            voice: p.voice,
            ..Default::default()
        };
        params.mic.noise.mode = NoiseMode::Strong;
        let mut chain = DspChain::new(SAMPLE_RATE as f32, 1024);
        chain.set_params(&params);
        let t0 = std::time::Instant::now();
        for block in input.chunks(480) {
            let k = block.len();
            chain.process(block, &mut l[..k], &mut r[..k]);
        }
        let el = t0.elapsed().as_secs_f64();
        println!(
            "{:<14} {:>10.1} {:>11.2}% {:>8.1}ms",
            p.id,
            seconds as f64 / el,
            el / seconds as f64 * 100.0,
            chain.latency() as f64 * 1000.0 / SAMPLE_RATE as f64
        );
    }
}

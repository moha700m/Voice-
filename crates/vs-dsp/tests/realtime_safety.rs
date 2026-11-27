//! Verifies the real-time contract: after construction, `set_params` and `process` must never touch
//! the heap (no allocation, reallocation or deallocation) — for every built-in preset and noise mode.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use vs_dsp::params::*;
use vs_dsp::presets::builtin_presets;
use vs_dsp::DspChain;

struct CountingAlloc;

// Per-thread counters so tests running in parallel cannot disturb each other.
thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

#[inline]
fn record() {
    let _ = ARMED.try_with(|a| {
        if a.get() {
            let _ = EVENTS.try_with(|e| e.set(e.get() + 1));
        }
    });
}

fn arm(on: bool) {
    ARMED.with(|a| a.set(on));
}

fn events() -> usize {
    EVENTS.with(|e| e.get())
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record();
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record();
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[test]
fn processing_never_allocates() {
    let presets = builtin_presets();
    let mut chain = DspChain::new(48_000.0, 1024);
    let input: Vec<f32> = (0..48_000)
        .map(|i| 0.2 * (i as f32 * 0.031).sin() * (i as f32 * 0.0007).sin())
        .collect();
    let mut l = vec![0.0f32; 480];
    let mut r = vec![0.0f32; 480];
    // Warm-up: lets RNNoise's FFT dependency create its per-thread scratch (see test below).
    chain.process(&input[..960], &mut vec![0.0; 960], &mut vec![0.0; 960]);
    let modes = [
        NoiseMode::Off,
        NoiseMode::Low,
        NoiseMode::Medium,
        NoiseMode::Strong,
    ];
    let mut params: Vec<DspParams> = Vec::new();
    for (i, p) in presets.iter().enumerate() {
        let mut d = DspParams {
            voice: p.voice,
            ..Default::default()
        };
        d.mic.noise.mode = modes[i % modes.len()];
        d.mic.agc.enabled = i % 2 == 0;
        d.mic.gate.enabled = i % 3 == 0;
        d.mic.deesser.enabled = true;
        d.mic.eq.enabled = true;
        d.voice_enabled = i % 5 != 4;
        params.push(d);
    }

    let start = events();
    let mut in_set = 0;
    arm(true);
    for p in &params {
        let before = events();
        chain.set_params(p);
        in_set += events() - before;
        for block in input.chunks(480) {
            chain.process(block, &mut l[..block.len()], &mut r[..block.len()]);
        }
        let _ = chain.telemetry();
    }
    arm(false);

    let total = events() - start;
    assert_eq!(
        total,
        0,
        "the audio path touched the heap ({in_set} in set_params, {} in process)",
        total - in_set
    );
    assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()));
}

/// nnnoiseless (via easyfft) lazily creates thread-local FFT scratch buffers on the first frame a
/// thread processes. That one-time initialisation happens in the very first audio callback (before
/// any audio is heard); afterwards the stage must be allocation free.
#[test]
fn noise_suppressor_allocates_only_on_first_use_per_thread() {
    use vs_dsp::denoise::{DenoiseConfig, NoiseSuppressor};
    let x: Vec<f32> = (0..48_000)
        .map(|i| 0.2 * (i as f32 * 0.031).sin())
        .collect();
    std::thread::spawn(move || {
        let mut ns = NoiseSuppressor::new(48_000.0);
        ns.configure(DenoiseConfig::default());
        for &v in &x[..960] {
            ns.process(v);
        }
        let before = events();
        arm(true);
        for &v in &x {
            ns.process(v);
        }
        arm(false);
        assert_eq!(events() - before, 0);
    })
    .join()
    .unwrap();
}

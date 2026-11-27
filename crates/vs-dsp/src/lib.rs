//! # vs-dsp — Voice Studio signal processing
//!
//! Pure DSP with no audio-device dependencies, so everything here can be unit tested offline.
//!
//! Real-time rules followed throughout the crate:
//! * all memory is allocated in constructors;
//! * `configure`/`set_params`/`process` never allocate, lock or block;
//! * every recursive filter flushes denormals and every stage boundary sanitises NaN/inf.

// Tests favour readable step-by-step setup over struct-literal style.
#![cfg_attr(
    test,
    allow(clippy::field_reassign_with_default, clippy::needless_range_loop)
)]

pub mod biquad;
pub mod chain;
pub mod denoise;
pub mod dynamics;
pub mod effects;
pub mod meter;
pub mod params;
pub mod presets;
pub mod resample;
pub mod spectral;
#[doc(hidden)]
pub mod testsig;
pub mod util;
pub mod wiener;

/// Internal processing sample rate. RNNoise is trained at 48 kHz, so the whole chain runs there and
/// devices at other rates are converted at the edges.
pub const SAMPLE_RATE: u32 = 48_000;

pub use chain::{DspChain, Telemetry};
pub use params::*;
pub use spectral::SpectralMode;

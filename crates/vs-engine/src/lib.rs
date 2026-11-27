//! # vs-engine — Voice Studio audio engine
//!
//! Native, real-time audio I/O around the [`vs_dsp`] processing chain:
//!
//! * [`devices`] — enumeration, VB-CABLE detection, device lookup.
//! * [`routing`] — feedback-loop and risky-configuration checks.
//! * [`engine`] — stream lifecycle on a control thread, recovery, preview player.
//! * [`processor`] / [`output`] — code running inside the audio callbacks.
//! * [`mixer`] — soundboard voices and real-time messages.
//! * [`sound`] — decoding of audio files, WAV writing.
//!
//! The audio engine is independent from any UI: the desktop app talks to it through
//! [`AudioEngine`], and it never sends audio through the UI layer.

// Tests favour readable step-by-step setup over struct-literal style.
#![cfg_attr(
    test,
    allow(clippy::field_reassign_with_default, clippy::needless_range_loop)
)]

pub mod devices;
pub mod engine;
pub mod mixer;
pub mod output;
pub mod processor;
pub mod routing;
pub mod shared;
pub mod sound;

pub use devices::{
    list_devices, DeviceInfo, DeviceList, DeviceRef, VirtualCableStatus, VirtualKind,
};
pub use engine::{
    AudioEngine, EngineConfig, EngineError, EngineEvent, EngineState, EngineStatus,
    PerformanceProfile, StreamInfo,
};
pub use shared::{Controls, InputChannel, Stats, MAX_VOICES};
pub use sound::{decode_file, SoundData};
pub use vs_dsp;

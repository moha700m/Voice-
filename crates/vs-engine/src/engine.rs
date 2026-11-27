//! The audio engine: owns the cpal streams on a dedicated control thread, applies commands from the
//! application, recovers from device loss and reports status/events.
//!
//! Threads:
//! * **control thread** (this module) — opens/closes streams, forwards commands to the audio thread
//!   through a wait-free ring, disposes of objects returned by the audio thread, retries after
//!   device errors, drives the preview player.
//! * **input callback** — runs [`Processor`] (all DSP).
//! * **output callbacks** — run [`OutputPump`] for the virtual microphone and the monitor.

use crate::devices::{device_name, find_device, format_name, DeviceRef};
use crate::mixer::{Recording, RtCommand, RtReturn};
use crate::output::{Bus, OutputPump};
use crate::processor::{Processor, ProcessorIo};
use crate::routing::{self, RoutingIssue, RoutingPlan};
use crate::shared::{Controls, Stats};
use crate::sound::SoundData;
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vs_dsp::resample::Resampler;
use vs_dsp::{DspParams, SAMPLE_RATE};

const STREAM_TIMEOUT: Option<Duration> = Some(Duration::from_secs(5));

/// Hands an object to an audio callback. The callback takes it on its first invocation (a single
/// uncontended `try_lock`), so a failed stream build does not lose the object and can be retried.
type Handoff<T> = Arc<Mutex<Option<T>>>;

fn handoff<T>(v: T) -> Handoff<T> {
    Arc::new(Mutex::new(Some(v)))
}

#[inline]
fn claim<T>(local: &mut Option<T>, cell: &Handoff<T>) {
    if local.is_none() {
        if let Ok(mut g) = cell.try_lock() {
            *local = g.take();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    LowLatency,
    #[default]
    Balanced,
    MaxStability,
}

impl PerformanceProfile {
    /// Requested device buffer size (frames). Falls back to the device default if unsupported.
    pub fn buffer_frames(self) -> u32 {
        match self {
            Self::LowLatency => 128,
            Self::Balanced => 480,
            Self::MaxStability => 1_024,
        }
    }
    /// Safety margin kept in the output rings (48 kHz frames).
    pub fn margin_frames(self) -> f32 {
        match self {
            Self::LowLatency => 120.0,
            Self::Balanced => 288.0,
            Self::MaxStability => 960.0,
        }
    }
    /// Pitch shifter FFT size.
    pub fn fft_size(self) -> usize {
        match self {
            Self::LowLatency => 768,
            _ => 1_024,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct EngineConfig {
    /// Microphone (`None` = system default input).
    pub input: Option<DeviceRef>,
    /// Virtual microphone output, normally "CABLE Input" (`None` = not used).
    pub virtual_output: Option<DeviceRef>,
    /// Monitor / headphones output (`None` = system default output).
    pub monitor_output: Option<DeviceRef>,
    /// Open the monitor stream at all (needed to hear yourself or the soundboard).
    pub monitor_stream: bool,
    pub profile: PerformanceProfile,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    pub device_name: String,
    pub device_id: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
    pub buffer_frames: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    Stopped,
    Running,
    /// A device disappeared; the engine retries automatically.
    Recovering,
    Error,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: EngineState,
    pub message: Option<String>,
    pub error_code: Option<String>,
    pub input: Option<StreamInfo>,
    pub virtual_output: Option<StreamInfo>,
    pub monitor: Option<StreamInfo>,
    pub profile: PerformanceProfile,
    pub issues: Vec<RoutingIssue>,
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self {
            state: EngineState::Stopped,
            message: None,
            error_code: None,
            input: None,
            virtual_output: None,
            monitor: None,
            profile: PerformanceProfile::Balanced,
            issues: Vec::new(),
        }
    }
}

#[derive(Debug, thiserror::Error, Clone, PartialEq)]
pub enum EngineError {
    #[error("No microphone was found.")]
    NoInputDevice,
    #[error("Audio device not found: {0}")]
    DeviceNotFound(String),
    #[error("Unsafe routing: {0}")]
    Routing(String),
    #[error("Could not open {0}: {1}")]
    Stream(String, String),
    #[error("The audio engine is not running.")]
    NotRunning,
    #[error("The audio engine thread has stopped.")]
    Disconnected,
}

impl EngineError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoInputDevice => "no_input_device",
            Self::DeviceNotFound(_) => "device_not_found",
            Self::Routing(_) => "routing",
            Self::Stream(..) => "stream",
            Self::NotRunning => "not_running",
            Self::Disconnected => "disconnected",
        }
    }
}

#[derive(Debug, Clone)]
// Events are rare (state changes only), so the size of the status variant does not matter.
#[allow(clippy::large_enum_variant)]
pub enum EngineEvent {
    Status(EngineStatus),
    RecordingFinished { seconds: f32 },
    FeedbackProtection,
    PreviewFinished,
}

type EventSink = Arc<dyn Fn(EngineEvent) + Send + Sync>;

/// State shared between the public handle and the control thread.
pub struct EngineShared {
    pub controls: Arc<Controls>,
    pub stats: Arc<Stats>,
    status: Mutex<EngineStatus>,
    scope: Mutex<Option<rtrb::Consumer<f32>>>,
    recording: Mutex<Option<(Arc<SoundData>, Arc<SoundData>)>>,
    events: EventSink,
}

enum Ctl {
    Start(
        EngineConfig,
        mpsc::Sender<Result<EngineStatus, EngineError>>,
    ),
    Stop(mpsc::Sender<EngineStatus>),
    Params(Box<DspParams>),
    Play {
        key: u64,
        data: Arc<SoundData>,
        gain: f32,
        to_monitor: bool,
    },
    StopSound(u64),
    StopAll,
    Record(f32, mpsc::Sender<Result<(), EngineError>>),
    CancelRecord,
    Preview {
        data: Arc<SoundData>,
        gain: f32,
        device: Option<DeviceRef>,
        reply: mpsc::Sender<Result<(), EngineError>>,
    },
    StopPreview,
    Shutdown,
}

/// Public, thread-safe engine handle.
pub struct AudioEngine {
    tx: mpsc::Sender<Ctl>,
    shared: Arc<EngineShared>,
    thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    pub fn new(events: impl Fn(EngineEvent) + Send + Sync + 'static) -> Self {
        let shared = Arc::new(EngineShared {
            controls: Arc::new(Controls::default()),
            stats: Arc::new(Stats::default()),
            status: Mutex::new(EngineStatus::default()),
            scope: Mutex::new(None),
            recording: Mutex::new(None),
            events: Arc::new(events),
        });
        let (tx, rx) = mpsc::channel();
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("vs-engine-control".into())
            .spawn(move || ControlThread::new(sh).run(rx))
            .expect("failed to spawn engine control thread");
        Self {
            tx,
            shared,
            thread: Some(thread),
        }
    }

    pub fn controls(&self) -> &Controls {
        &self.shared.controls
    }

    pub fn stats(&self) -> &Stats {
        &self.shared.stats
    }

    pub fn status(&self) -> EngineStatus {
        self.shared
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn is_running(&self) -> bool {
        self.status().state == EngineState::Running
    }

    pub fn start(&self, cfg: EngineConfig) -> Result<EngineStatus, EngineError> {
        let (rtx, rrx) = mpsc::channel();
        self.tx
            .send(Ctl::Start(cfg, rtx))
            .map_err(|_| EngineError::Disconnected)?;
        rrx.recv().map_err(|_| EngineError::Disconnected)?
    }

    pub fn stop(&self) -> EngineStatus {
        let (rtx, rrx) = mpsc::channel();
        if self.tx.send(Ctl::Stop(rtx)).is_err() {
            return EngineStatus::default();
        }
        rrx.recv().unwrap_or_default()
    }

    /// Replace all DSP parameters (applied click-free on the audio thread).
    pub fn set_params(&self, p: DspParams) {
        let _ = self.tx.send(Ctl::Params(Box::new(p)));
    }

    pub fn play_sound(&self, key: u64, data: Arc<SoundData>, gain: f32, to_monitor: bool) {
        let _ = self.tx.send(Ctl::Play {
            key,
            data,
            gain,
            to_monitor,
        });
    }

    pub fn stop_sound(&self, key: u64) {
        let _ = self.tx.send(Ctl::StopSound(key));
    }

    pub fn stop_all_sounds(&self) {
        let _ = self.tx.send(Ctl::StopAll);
    }

    /// Record `seconds` of raw and processed audio for the before/after comparison.
    pub fn start_recording(&self, seconds: f32) -> Result<(), EngineError> {
        let (rtx, rrx) = mpsc::channel();
        self.tx
            .send(Ctl::Record(seconds, rtx))
            .map_err(|_| EngineError::Disconnected)?;
        rrx.recv().map_err(|_| EngineError::Disconnected)?
    }

    pub fn cancel_recording(&self) {
        let _ = self.tx.send(Ctl::CancelRecord);
    }

    /// Last completed test recording: (before = raw mic, after = processed).
    pub fn last_recording(&self) -> Option<(Arc<SoundData>, Arc<SoundData>)> {
        self.shared.recording.lock().ok().and_then(|r| r.clone())
    }

    /// Play a clip only to the local listener (monitor device or the given/default output).
    pub fn preview(
        &self,
        data: Arc<SoundData>,
        gain: f32,
        device: Option<DeviceRef>,
    ) -> Result<(), EngineError> {
        let (rtx, rrx) = mpsc::channel();
        self.tx
            .send(Ctl::Preview {
                data,
                gain,
                device,
                reply: rtx,
            })
            .map_err(|_| EngineError::Disconnected)?;
        rrx.recv().map_err(|_| EngineError::Disconnected)?
    }

    pub fn stop_preview(&self) {
        let _ = self.tx.send(Ctl::StopPreview);
    }

    /// Move the latest processed output samples (48 kHz mono) into `out` for visualisation.
    pub fn read_scope(&self, out: &mut Vec<f32>, max: usize) {
        if let Ok(mut guard) = self.shared.scope.lock() {
            if let Some(c) = guard.as_mut() {
                let n = c.slots();
                if let Ok(chunk) = c.read_chunk(n) {
                    let (a, b) = chunk.as_slices();
                    out.extend_from_slice(a);
                    out.extend_from_slice(b);
                    chunk.commit_all();
                }
            }
        }
        if out.len() > max {
            out.drain(..out.len() - max);
        }
    }

    /// Estimated end-to-end latency in milliseconds (input buffer + DSP + output buffering).
    pub fn latency_ms(&self) -> f32 {
        let st = self.status();
        if st.state != EngineState::Running {
            return 0.0;
        }
        let s = self.stats();
        let sr = SAMPLE_RATE as f32;
        let dsp = s.dsp_latency_frames.load(Ordering::Relaxed) as f32 / sr;
        let input = st
            .input
            .as_ref()
            .and_then(|i| i.buffer_frames.map(|b| b as f32 / i.sample_rate as f32))
            .unwrap_or(0.01);
        let out_frames = if st.virtual_output.is_some() {
            s.virtual_fill_frames.load(Ordering::Relaxed)
        } else {
            s.monitor_fill_frames.load(Ordering::Relaxed)
        } as f32;
        let out_dev = st
            .virtual_output
            .as_ref()
            .or(st.monitor.as_ref())
            .and_then(|o| o.buffer_frames.map(|b| b as f32 / o.sample_rate as f32))
            .unwrap_or(0.01);
        (input + dsp + out_frames / sr + out_dev) * 1_000.0
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(Ctl::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// ---------------------------------------------------------------------------
// Stream error reporting
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ErrorSlot {
    failed: AtomicBool,
    xruns: AtomicU32,
    message: Mutex<Option<String>>,
}

impl ErrorSlot {
    fn report(&self, what: &str, err: cpal::Error) {
        match err.kind() {
            // The stream keeps running after these.
            cpal::ErrorKind::DeviceChanged => {}
            cpal::ErrorKind::Xrun => {
                self.xruns.fetch_add(1, Ordering::Relaxed);
            }
            _ => {
                if let Ok(mut m) = self.message.try_lock() {
                    *m = Some(format!("{what}: {err}"));
                }
                self.failed.store(true, Ordering::Release);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Control thread
// ---------------------------------------------------------------------------

struct Running {
    cfg: EngineConfig,
    _streams: Vec<cpal::Stream>,
    commands: rtrb::Producer<RtCommand>,
    returns: rtrb::Consumer<RtReturn>,
    errors: Arc<ErrorSlot>,
    monitor_device: Option<DeviceRef>,
}

struct Preview {
    _stream: cpal::Stream,
    done: Arc<AtomicBool>,
}

struct ControlThread {
    shared: Arc<EngineShared>,
    params: DspParams,
    running: Option<Running>,
    recovering: Option<(EngineConfig, Instant)>,
    preview: Option<Preview>,
    feedback_seen: u32,
}

fn chosen_config(
    device: &cpal::Device,
    input: bool,
    profile: PerformanceProfile,
) -> Result<(StreamConfig, SampleFormat, SupportedBufferSize), cpal::Error> {
    let default = if input {
        device.default_input_config()?
    } else {
        device.default_output_config()?
    };
    let mut rate = default.sample_rate();
    let ranges: Vec<_> = if input {
        device.supported_input_configs()?.collect()
    } else {
        device.supported_output_configs()?.collect()
    };
    // Prefer 48 kHz (no conversion needed) with the device's default channel count/format.
    if rate != SAMPLE_RATE
        && ranges.iter().any(|r| {
            r.channels() == default.channels()
                && r.sample_format() == default.sample_format()
                && r.contains_rate(SAMPLE_RATE)
        })
    {
        rate = SAMPLE_RATE;
    }
    let wanted = profile.buffer_frames();
    let buffer_size = match default.buffer_size() {
        SupportedBufferSize::Range { min, max } if wanted >= *min && wanted <= *max => {
            cpal::BufferSize::Fixed(wanted)
        }
        _ => cpal::BufferSize::Default,
    };
    Ok((
        StreamConfig {
            channels: default.channels(),
            sample_rate: rate,
            buffer_size,
        },
        default.sample_format(),
        *default.buffer_size(),
    ))
}

fn stream_info(
    device: &cpal::Device,
    cfg: &StreamConfig,
    fmt: SampleFormat,
    actual: Option<u32>,
) -> StreamInfo {
    StreamInfo {
        device_name: device_name(device),
        device_id: device.id().map(|i| i.to_string()).unwrap_or_default(),
        sample_rate: cfg.sample_rate,
        channels: cfg.channels,
        sample_format: format_name(fmt),
        buffer_frames: actual.or(match cfg.buffer_size {
            cpal::BufferSize::Fixed(f) => Some(f),
            cpal::BufferSize::Default => None,
        }),
    }
}

fn build_input<T>(
    device: &cpal::Device,
    cfg: &StreamConfig,
    cell: Handoff<Processor>,
    controls: Arc<Controls>,
    errors: Arc<ErrorSlot>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = cfg.channels.max(1) as usize;
    let rate = cfg.sample_rate as f64;
    let mut local: Option<Processor> = None;
    device.build_input_stream::<T, _, _>(
        *cfg,
        move |data: &[T], _| {
            claim(&mut local, &cell);
            let Some(processor) = local.as_mut() else {
                return;
            };
            let t0 = Instant::now();
            processor.begin();
            let mode = controls.input_channel.load(Ordering::Relaxed);
            for frame in data.chunks_exact(channels) {
                let x = if channels == 1 {
                    frame[0].to_sample::<f32>()
                } else {
                    match mode {
                        1 => frame[0].to_sample::<f32>(),
                        2 => frame[1].to_sample::<f32>(),
                        _ => {
                            frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>()
                                / channels as f32
                        }
                    }
                };
                processor.push(x);
            }
            let frames = data.len() / channels;
            processor.end(frames as f64 / rate, t0.elapsed().as_secs_f64());
        },
        move |e| errors.report("microphone", e),
        STREAM_TIMEOUT,
    )
}

fn build_output<T>(
    device: &cpal::Device,
    cfg: &StreamConfig,
    cell: Handoff<OutputPump>,
    errors: Arc<ErrorSlot>,
    label: &'static str,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = cfg.channels.max(1) as usize;
    let mut local: Option<OutputPump> = None;
    device.build_output_stream::<T, _, _>(
        *cfg,
        move |data: &mut [T], _| {
            claim(&mut local, &cell);
            let frames = data.len() / channels;
            let Some(pump) = local.as_mut() else {
                for s in data.iter_mut() {
                    *s = T::EQUILIBRIUM;
                }
                return;
            };
            pump.fill(frames, |i, l, r| {
                let f = &mut data[i * channels..(i + 1) * channels];
                if channels == 1 {
                    f[0] = T::from_sample(0.5 * (l + r));
                } else {
                    f[0] = T::from_sample(l);
                    f[1] = T::from_sample(r);
                    for s in f.iter_mut().skip(2) {
                        *s = T::EQUILIBRIUM;
                    }
                }
            });
        },
        move |e| errors.report(label, e),
        STREAM_TIMEOUT,
    )
}

macro_rules! dispatch_format {
    ($fmt:expr, $func:ident, $($args:expr),*) => {
        match $fmt {
            SampleFormat::F32 => $func::<f32>($($args),*),
            SampleFormat::I16 => $func::<i16>($($args),*),
            SampleFormat::U16 => $func::<u16>($($args),*),
            SampleFormat::I32 => $func::<i32>($($args),*),
            SampleFormat::U32 => $func::<u32>($($args),*),
            SampleFormat::I8 => $func::<i8>($($args),*),
            SampleFormat::U8 => $func::<u8>($($args),*),
            SampleFormat::F64 => $func::<f64>($($args),*),
            SampleFormat::I64 => $func::<i64>($($args),*),
            SampleFormat::U64 => $func::<u64>($($args),*),
            SampleFormat::I24 => $func::<cpal::I24>($($args),*),
            other => Err(cpal::Error::with_message(
                cpal::ErrorKind::UnsupportedConfig,
                format!("sample format {other:?} is not supported"),
            )),
        }
    };
}

/// Try with the requested buffer size first, then with the device default.
fn open_with_fallback<F>(
    mut cfg: StreamConfig,
    mut open: F,
) -> Result<(cpal::Stream, StreamConfig), cpal::Error>
where
    F: FnMut(&StreamConfig) -> Result<cpal::Stream, cpal::Error>,
{
    match open(&cfg) {
        Ok(s) => Ok((s, cfg)),
        Err(e) if cfg.buffer_size != cpal::BufferSize::Default => {
            log::warn!("fixed buffer size rejected ({e}); retrying with device default");
            cfg.buffer_size = cpal::BufferSize::Default;
            open(&cfg).map(|s| (s, cfg))
        }
        Err(e) => Err(e),
    }
}

impl ControlThread {
    fn new(shared: Arc<EngineShared>) -> Self {
        Self {
            shared,
            params: DspParams::default(),
            running: None,
            recovering: None,
            preview: None,
            feedback_seen: 0,
        }
    }

    fn set_status(&self, status: EngineStatus) {
        if let Ok(mut s) = self.shared.status.lock() {
            if *s == status {
                return;
            }
            *s = status.clone();
        }
        (self.shared.events)(EngineEvent::Status(status));
    }

    fn run(mut self, rx: mpsc::Receiver<Ctl>) {
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Ctl::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.housekeeping();
        }
        self.preview = None;
        self.teardown();
    }

    fn send_rt(&mut self, cmd: RtCommand) {
        if let Some(r) = self.running.as_mut() {
            if let Err(rtrb::PushError::Full(cmd)) = r.commands.push(cmd) {
                log::warn!("audio command queue full; dropping command");
                drop(cmd);
            }
        }
    }

    fn handle(&mut self, msg: Ctl) {
        match msg {
            Ctl::Start(cfg, reply) => {
                self.recovering = None;
                let res = self.start(cfg.clone());
                match &res {
                    Ok(st) => self.set_status(st.clone()),
                    Err(e) => self.set_status(EngineStatus {
                        state: EngineState::Error,
                        message: Some(e.to_string()),
                        error_code: Some(e.code().into()),
                        profile: cfg.profile,
                        ..Default::default()
                    }),
                }
                let _ = reply.send(res);
            }
            Ctl::Stop(reply) => {
                self.recovering = None;
                self.teardown();
                let st = EngineStatus::default();
                self.set_status(st.clone());
                let _ = reply.send(st);
            }
            Ctl::Params(p) => {
                self.params = *p;
                let p = self.params;
                self.send_rt(RtCommand::SetParams(p));
            }
            Ctl::Play {
                key,
                data,
                gain,
                to_monitor,
            } => self.send_rt(RtCommand::PlaySound {
                key,
                data,
                gain,
                to_monitor,
            }),
            Ctl::StopSound(k) => self.send_rt(RtCommand::StopSound(k)),
            Ctl::StopAll => self.send_rt(RtCommand::StopAllSounds),
            Ctl::Record(secs, reply) => {
                if self.running.is_none() {
                    let _ = reply.send(Err(EngineError::NotRunning));
                    return;
                }
                self.shared.stats.recording_progress.store(0.0);
                self.send_rt(RtCommand::StartRecording(Box::new(Recording::new(secs))));
                let _ = reply.send(Ok(()));
            }
            Ctl::CancelRecord => self.send_rt(RtCommand::CancelRecording),
            Ctl::Preview {
                data,
                gain,
                device,
                reply,
            } => {
                self.preview = None;
                let device =
                    device.or_else(|| self.running.as_ref().and_then(|r| r.monitor_device.clone()));
                let res = start_preview(data, gain, device.as_ref());
                let _ = reply.send(res.map(|p| {
                    self.preview = Some(p);
                }));
            }
            Ctl::StopPreview => self.preview = None,
            Ctl::Shutdown => {}
        }
    }

    fn housekeeping(&mut self) {
        // Dispose of objects returned from the audio thread.
        let mut finished = None;
        if let Some(r) = self.running.as_mut() {
            while let Ok(item) = r.returns.pop() {
                match item {
                    RtReturn::Sound(d) => drop(d),
                    RtReturn::Cancelled(rec) => drop(rec),
                    RtReturn::Recording(rec) => finished = Some(rec),
                }
            }
        }
        if let Some(rec) = finished {
            let before = Arc::new(SoundData::from_mono_48k(&rec.raw));
            let after = Arc::new(SoundData {
                samples: rec.processed,
            });
            let seconds = before.duration_secs();
            if let Ok(mut slot) = self.shared.recording.lock() {
                *slot = Some((before, after));
            }
            (self.shared.events)(EngineEvent::RecordingFinished { seconds });
        }

        // Feedback protection trips are reported once each.
        let trips = self.shared.stats.feedback_trips.load(Ordering::Relaxed);
        if trips != self.feedback_seen {
            self.feedback_seen = trips;
            (self.shared.events)(EngineEvent::FeedbackProtection);
        }

        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.done.load(Ordering::Relaxed))
        {
            self.preview = None;
            (self.shared.events)(EngineEvent::PreviewFinished);
        }

        // Device loss → tear down and retry periodically.
        let failed = self
            .running
            .as_ref()
            .filter(|r| r.errors.failed.load(Ordering::Acquire))
            .map(|r| {
                let msg = r.errors.message.lock().ok().and_then(|m| m.clone());
                (r.cfg.clone(), msg)
            });
        if let Some((cfg, msg)) = failed {
            log::warn!("audio stream failed: {msg:?}; recovering");
            self.shared
                .stats
                .stream_errors
                .fetch_add(1, Ordering::Relaxed);
            self.teardown();
            self.recovering = Some((cfg.clone(), Instant::now() + Duration::from_millis(800)));
            self.set_status(EngineStatus {
                state: EngineState::Recovering,
                message: msg,
                error_code: Some("device_lost".into()),
                profile: cfg.profile,
                ..Default::default()
            });
        }
        if let Some((cfg, at)) = self.recovering.clone() {
            if Instant::now() >= at {
                match self.start(cfg.clone()) {
                    Ok(st) => {
                        self.recovering = None;
                        self.set_status(st);
                    }
                    Err(e) => {
                        self.recovering =
                            Some((cfg.clone(), Instant::now() + Duration::from_secs(2)));
                        self.set_status(EngineStatus {
                            state: EngineState::Recovering,
                            message: Some(e.to_string()),
                            error_code: Some(e.code().into()),
                            profile: cfg.profile,
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }

    fn teardown(&mut self) {
        if let Some(r) = self.running.take() {
            drop(r._streams);
            let mut returns = r.returns;
            while let Ok(item) = returns.pop() {
                drop(item);
            }
        }
        if let Ok(mut s) = self.shared.scope.lock() {
            *s = None;
        }
        self.shared
            .controls
            .ptt_pressed
            .store(false, Ordering::Relaxed);
    }

    fn start(&mut self, cfg: EngineConfig) -> Result<EngineStatus, EngineError> {
        self.teardown();
        let stats = self.shared.stats.clone();
        stats.reset_counters();

        let input_dev = find_device(cfg.input.as_ref(), true).ok_or_else(|| match &cfg.input {
            Some(r) => EngineError::DeviceNotFound(r.name.clone()),
            None => EngineError::NoInputDevice,
        })?;
        let virt_dev = match &cfg.virtual_output {
            Some(r) => Some(
                find_device(Some(r), false)
                    .ok_or_else(|| EngineError::DeviceNotFound(r.name.clone()))?,
            ),
            None => None,
        };
        let mut mon_dev = if cfg.monitor_stream {
            find_device(cfg.monitor_output.as_ref(), false)
        } else {
            None
        };
        // Never open the virtual cable a second time as "monitor" (e.g. when CABLE Input is the
        // Windows default output).
        if let (Some(m), Some(v)) = (&mon_dev, &virt_dev) {
            if m.id().ok() == v.id().ok() {
                mon_dev = None;
            }
        }

        let input_name = device_name(&input_dev);
        let virt_name = virt_dev.as_ref().map(device_name);
        let mon_name = mon_dev.as_ref().map(device_name);
        let mon_type = mon_dev.as_ref().and_then(|d| {
            d.description()
                .ok()
                .map(|x| format!("{:?}", x.device_type()).to_lowercase())
        });
        let issues = routing::validate(&RoutingPlan {
            input_name: Some(&input_name),
            virtual_output_name: virt_name.as_deref(),
            monitor_name: mon_name.as_deref(),
            monitor_type: mon_type.as_deref(),
            monitor_enabled: self.shared.controls.monitor_enabled.load(Ordering::Relaxed),
        });
        if let Some(e) = issues
            .iter()
            .find(|i| i.severity == routing::Severity::Error)
        {
            return Err(EngineError::Routing(e.detail.clone()));
        }

        let errors = Arc::new(ErrorSlot::default());
        let (cmd_tx, cmd_rx) = rtrb::RingBuffer::<RtCommand>::new(256);
        let (ret_tx, ret_rx) = rtrb::RingBuffer::<RtReturn>::new(1_024);
        let (scope_tx, scope_rx) = rtrb::RingBuffer::<f32>::new(SAMPLE_RATE as usize);
        let ring = SAMPLE_RATE as usize * 2; // 1 s of stereo audio
        let mut streams = Vec::new();

        // Outputs first, so the input never pushes into a ring nobody reads.
        let mut virt_info = None;
        let mut virt_tx = None;
        if let Some(dev) = &virt_dev {
            let (tx, rx) = rtrb::RingBuffer::<f32>::new(ring);
            let (scfg, fmt, _) = chosen_config(dev, false, cfg.profile)
                .map_err(|e| EngineError::Stream(device_name(dev), e.to_string()))?;
            let cell = handoff(OutputPump::new(
                rx,
                scfg.sample_rate,
                cfg.profile.margin_frames(),
                stats.clone(),
                Bus::Virtual,
            ));
            let errs = errors.clone();
            let (stream, used) = open_with_fallback(scfg, |c| {
                dispatch_format!(
                    fmt,
                    build_output,
                    dev,
                    c,
                    cell.clone(),
                    errs.clone(),
                    "virtual microphone"
                )
            })
            .map_err(|e| EngineError::Stream(device_name(dev), e.to_string()))?;
            stream
                .play()
                .map_err(|e| EngineError::Stream(device_name(dev), e.to_string()))?;
            let actual = stream.buffer_size().ok();
            virt_info = Some(stream_info(dev, &used, fmt, actual));
            streams.push(stream);
            virt_tx = Some(tx);
        }

        let mut mon_info = None;
        let mut mon_tx = None;
        if let Some(dev) = &mon_dev {
            let (tx, rx) = rtrb::RingBuffer::<f32>::new(ring);
            match chosen_config(dev, false, cfg.profile) {
                Ok((scfg, fmt, _)) => {
                    let cell = handoff(OutputPump::new(
                        rx,
                        scfg.sample_rate,
                        cfg.profile.margin_frames(),
                        stats.clone(),
                        Bus::Monitor,
                    ));
                    let errs = errors.clone();
                    let res = open_with_fallback(scfg, |c| {
                        dispatch_format!(
                            fmt,
                            build_output,
                            dev,
                            c,
                            cell.clone(),
                            errs.clone(),
                            "monitor"
                        )
                    });
                    match res {
                        Ok((stream, used)) if stream.play().is_ok() => {
                            let actual = stream.buffer_size().ok();
                            mon_info = Some(stream_info(dev, &used, fmt, actual));
                            streams.push(stream);
                            mon_tx = Some(tx);
                        }
                        // The monitor is optional: keep going without it.
                        Ok(_) => log::warn!("monitor stream failed to start"),
                        Err(e) => log::warn!("monitor stream unavailable: {e}"),
                    }
                }
                Err(e) => log::warn!("monitor device unusable: {e}"),
            }
        }

        let (icfg, ifmt, _) = chosen_config(&input_dev, true, cfg.profile)
            .map_err(|e| EngineError::Stream(input_name.clone(), e.to_string()))?;
        let io = ProcessorIo {
            commands: cmd_rx,
            returns: ret_tx,
            virtual_out: virt_tx,
            monitor_out: mon_tx,
            scope: scope_tx,
        };
        let cell = handoff(Processor::new(
            icfg.sample_rate,
            cfg.profile.fft_size(),
            &self.params,
            io,
            self.shared.controls.clone(),
            stats.clone(),
        ));
        let errs = errors.clone();
        let controls = self.shared.controls.clone();
        let (istream, iused) = open_with_fallback(icfg, |c| {
            dispatch_format!(
                ifmt,
                build_input,
                &input_dev,
                c,
                cell.clone(),
                controls.clone(),
                errs.clone()
            )
        })
        .map_err(|e| EngineError::Stream(input_name.clone(), e.to_string()))?;
        istream
            .play()
            .map_err(|e| EngineError::Stream(input_name.clone(), e.to_string()))?;
        let actual = istream.buffer_size().ok();
        let input_info = stream_info(&input_dev, &iused, ifmt, actual);
        streams.push(istream);

        if let Ok(mut s) = self.shared.scope.lock() {
            *s = Some(scope_rx);
        }
        let monitor_device = mon_dev.as_ref().map(|d| DeviceRef {
            id: d.id().map(|i| i.to_string()).unwrap_or_default(),
            name: device_name(d),
        });
        self.running = Some(Running {
            cfg: cfg.clone(),
            _streams: streams,
            commands: cmd_tx,
            returns: ret_rx,
            errors,
            monitor_device,
        });
        Ok(EngineStatus {
            state: EngineState::Running,
            message: None,
            error_code: None,
            input: Some(input_info),
            virtual_output: virt_info,
            monitor: mon_info,
            profile: cfg.profile,
            issues,
        })
    }
}

// ---------------------------------------------------------------------------
// Preview player (local listening only — never routed to the virtual microphone)
// ---------------------------------------------------------------------------

fn start_preview(
    data: Arc<SoundData>,
    gain: f32,
    device: Option<&DeviceRef>,
) -> Result<Preview, EngineError> {
    let dev = find_device(device, false).ok_or_else(|| {
        EngineError::DeviceNotFound(
            device
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "default output".into()),
        )
    })?;
    let name = device_name(&dev);
    let (cfg, fmt, _) = chosen_config(&dev, false, PerformanceProfile::Balanced)
        .map_err(|e| EngineError::Stream(name.clone(), e.to_string()))?;
    let done = Arc::new(AtomicBool::new(false));
    let errors = Arc::new(ErrorSlot::default());

    fn build<T: SizedSample + FromSample<f32>>(
        dev: &cpal::Device,
        cfg: &StreamConfig,
        data: Arc<SoundData>,
        gain: f32,
        done: Arc<AtomicBool>,
        errors: Arc<ErrorSlot>,
    ) -> Result<cpal::Stream, cpal::Error> {
        let channels = cfg.channels.max(1) as usize;
        let mut rs = Resampler::new(SAMPLE_RATE, cfg.sample_rate, 2, 4_096);
        let mut pos = 0usize;
        let mut tail = 0usize;
        let gain = gain.clamp(0.0, 2.0);
        dev.build_output_stream::<T, _, _>(
            *cfg,
            move |out: &mut [T], _| {
                let frames = out.len() / channels;
                let mut fr = [0.0f32; 2];
                for i in 0..frames {
                    while !rs.can_pop() {
                        if pos < data.frames() {
                            rs.push(&data.samples[pos * 2..pos * 2 + 2]);
                            pos += 1;
                        } else {
                            rs.push(&[0.0, 0.0]);
                            tail += 1;
                        }
                    }
                    rs.pop(&mut fr);
                    let f = &mut out[i * channels..(i + 1) * channels];
                    if channels == 1 {
                        f[0] = T::from_sample(0.5 * (fr[0] + fr[1]) * gain);
                    } else {
                        f[0] = T::from_sample(fr[0] * gain);
                        f[1] = T::from_sample(fr[1] * gain);
                        for s in f.iter_mut().skip(2) {
                            *s = T::EQUILIBRIUM;
                        }
                    }
                }
                if tail > 64 {
                    done.store(true, Ordering::Relaxed);
                }
            },
            move |e| errors.report("preview", e),
            STREAM_TIMEOUT,
        )
    }

    let stream = dispatch_format!(fmt, build, &dev, &cfg, data, gain, done.clone(), errors)
        .map_err(|e| EngineError::Stream(name.clone(), e.to_string()))?;
    stream
        .play()
        .map_err(|e| EngineError::Stream(name, e.to_string()))?;
    Ok(Preview {
        _stream: stream,
        done,
    })
}

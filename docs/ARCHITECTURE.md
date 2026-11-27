# Architecture

```
┌──────────────────────────── React UI (src/) ────────────────────────────┐
│ Studio · Voice Effects · Soundboard · My Presets · Settings · Wizard     │
│ zustand store ── typed api.ts (invoke) ◄── events: meters (30 Hz),       │
│                                             engine-status, devices, …    │
└──────────────┬───────────────────────────────────────────▲──────────────┘
               │ Tauri commands (JSON, camelCase)          │ visual data only
┌──────────────▼──────────── src-tauri (Rust) ───────────────┴─────────────┐
│ commands.rs → core.rs (settings, presets, soundboard, profiles, backup)  │
│ storage.rs (atomic JSON files)   hotkeys.rs (global shortcuts, PTT)      │
│ background.rs (meter thread, device watcher)   tray.rs   logger.rs       │
└──────────────┬───────────────────────────────────────────────────────────┘
               │ AudioEngine handle (mpsc → control thread)
┌──────────────▼──────────── crates/vs-engine ─────────────────────────────┐
│ control thread: opens/closes cpal streams, forwards commands through a    │
│ wait-free rtrb ring, disposes objects returned by the audio thread,       │
│ retries after device loss, preview player                                 │
│                                                                           │
│  Mic (WASAPI) ─► input callback: Processor                                │
│      channel select → gain → resample→48 kHz → DspChain (128-frame blocks)│
│      → mute/PTT → + soundboard Mixer → master limiter                     │
│      ├─► ring ─► output callback (OutputPump, drift-compensated) ─► CABLE Input
│      └─► ring ─► output callback (OutputPump) ─► headphones (monitor)     │
└──────────────┬───────────────────────────────────────────────────────────┘
               │
┌──────────────▼──────────── crates/vs-dsp (pure DSP) ─────────────────────┐
│ HPF → Wiener (steady noise) → RNNoise + VAD gate → gate → expander → AGC  │
│ → EQ → de-esser → compressor → [voice] pitch/formant/robot/whisper        │
│ → ring-mod → distortion → bitcrush → band filter → EQ → bass → treble     │
│ → clarity → echo → chorus → flanger → phaser → delay → reverb → stereo    │
│ → trim → limiter                                                          │
└───────────────────────────────────────────────────────────────────────────┘
```

## Real-time rules

- The audio callbacks never lock, block, allocate or free. Verified by a test with a counting global
  allocator (`crates/vs-dsp/tests/realtime_safety.rs`). The one exception is a one-time initialisation
  of RNNoise's FFT scratch buffers on the first callback of the stream (inside `nnnoiseless`/`easyfft`).
- Parameters reach the audio thread as a complete `Copy` struct through a wait-free SPSC queue.
- Clips (`Arc<SoundData>`) and recording buffers are handed to the audio thread and **returned** to
  the control thread through a second queue, so their memory is released off the audio thread.
- Fast controls (volumes, mute, PTT, monitor) are atomics read per block; gains are ramped to avoid
  clicks. Effects switch on/off with short crossfades; stages that add latency (RNNoise, Wiener,
  pitch shifter) bypass completely when not needed.
- Visualisation uses a separate lossy ring (the UI receives ~30 frames/s of decimated waveform +
  spectrum, never audio).

## Clocks and sample rates

The DSP always runs at 48 kHz (RNNoise is trained at 48 kHz). Devices at other rates are converted
with a 32-tap Kaiser-windowed polyphase sinc resampler. The microphone clock drives processing; each
output runs its own callback and a proportional controller nudges its resampling ratio (±0.4 %) to
keep the ring fill at `max(input burst, output burst) + safety margin`. Underruns output silence,
re-prime and enlarge the margin; large backlogs are dropped at once. Simulated for 60 s at ±300 ppm
drift and mismatched block sizes without dropouts.

## Latency budget (48 kHz)

| Stage | Latency |
|---|---|
| RNNoise (10 ms frame + 10 ms look-ahead) | 20 ms (any mode except Off) |
| Wiener post-filter (512-pt STFT) | 10.7 ms (Medium, Strong) |
| Pitch/formant (1024-pt, 768-pt in Low latency) | 21.3 ms / 16 ms (only voices that shift pitch/formant or robot/whisper) |
| Limiters | 1.5 ms + 1 ms |
| Device buffers + ring margin | profile dependent (≈ 10–40 ms) |

## Noise suppression design

1. **Wiener post-filter** first: per-bin noise floor via minimum statistics (smoothed power tracking
   its minimum, rising ~3 dB per 1.5 s), decision-directed a-priori SNR, gain floor per mode
   (−10 dB Medium, −22 dB Strong), frequency smoothing against musical noise.
2. **RNNoise** (`nnnoiseless`): neural per-band gains, blended with the time-aligned dry signal by
   strength (0.75 Low, 0.93 Medium, 1.0 Strong).
3. **VAD gate**: RNNoise's voice probability (150 ms hold) attenuates between words (−6/−14/−36 dB),
   which is what removes keyboard and mouse clicks.

Measured through a clocked virtual cable with synthetic speech + fan noise + keyboard clicks:
Low −8.7 dB, Medium −24.4 dB, Strong −31.5 dB of background noise, speech level within ±1.4 dB.

## Pitch and formant engine

Peak-locked phase vocoder (Laroche & Dolson 1999): spectral peaks are detected (±1 bin local maxima
so ~100 Hz voices are resolved), each peak's region of influence is moved as a block and receives a
phase rotation accumulated per frame, keeping partials coherent. Formants follow a cepstrally
smoothed envelope (lifter ≈ 1.7 ms) re-applied at the shifted position, giving independent pitch and
formant control. *Robot* re-synthesises the envelope with a pulse train at a chosen pitch; *whisper*
uses random phase. Measured on synthesized speech: −4 st → ratio 0.793 (0.794 expected), −8 st →
0.634 (0.630), +5 st → 1.321 (1.335), +12 st → 2.000.

## Virtual microphone

Windows only exposes microphones through kernel audio drivers; Tauri/Rust cannot create one. Voice
Studio therefore targets the official **VB-CABLE** driver: it plays the processed signal into the
*CABLE Input* playback endpoint, and Windows exposes the same audio on the *CABLE Output* recording
endpoint for other apps. Detection is name-based (also VB-CABLE A/B/C/D, Hi-Fi Cable, VoiceMeeter and
"Virtual Audio Cable" lines). Routing validation refuses loops (mic = cable output of the same cable
we play into, monitor = virtual output) and warns about speaker monitoring or non-cable outputs.

## Persistence

`%APPDATA%\app.voicestudio.desktop\` holds `settings.json`, `presets.json`, `soundboard.json`,
`profiles.json`, the `sounds\` folder (imported files copied under unique names) and the log.
Writes are atomic; unknown/missing fields fall back to defaults (`#[serde(default)]`), corrupt files
are moved aside. Exports use a versioned envelope (`voice-studio/presets|profile|backup`).

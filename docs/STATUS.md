# Verification status and known limitations

This file states precisely what has been verified, how, and what has **not** been verified yet.

## Verified automatically

| Item | How |
|---|---|
| DSP correctness | 63 unit tests (`crates/vs-dsp`): filters vs analytic response, dynamics behaviour, noise reduction per mode on pink, fan, hum and keyboard noise, speech-level preservation, pitch accuracy, formant movement, resampler quality, effect behaviour, all 20 presets finite and audibly different. |
| Real-time safety | Counting-allocator test: no allocation/free in `set_params`/`process` across all presets and noise modes. |
| Engine logic | 33 tests: VB-CABLE detection, routing/feedback rules, mixer, decoding errors, 60 s drift simulations, full audio-thread processor (virtual + monitor buses, mute, PTT, soundboard, recording, feedback protection, limiter). |
| App logic | 14 tests: persistence & recovery from corrupt files, presets, profiles, soundboard, import/export, backup, hotkey toggles, diagnostics. |
| UI | 12 tests (translations complete in Arabic and English, hotkey conversion, formatting); TypeScript strict type-check, ESLint, Prettier; production build. |
| Licenses | `npm run licenses` checks ~700 Rust/npm dependencies against an allow-list (no GPL/LGPL-only). |
| Windows build | On GitHub Actions `windows-latest` the full Rust test suite passes with the WASAPI backend, and the release app plus the **NSIS (`-setup.exe`) and MSI installers are built** and uploaded as artifacts (`voice-studio-windows-installers`, `voice-studio-windows-exe`). |

## Verified with real audio streams (Linux container, not Windows)

The development environment has no sound card and no Windows. To exercise the *real* cpal streaming
path, three PulseAudio null sinks were set up as a clocked virtual cable that behaves like VB-CABLE
(`MicFeed` → engine input, engine → `CABLE Input`, monitor → `Headphones`), with ALSA device names
mimicking VB-CABLE so detection is exercised too.

- Streams opened at 48 kHz with 320-frame buffers, ~150 callbacks/s, DSP load ≈ 2.5 % of one core.
- Estimated end-to-end latency 55–65 ms (Medium noise suppression + pitch shifter).
- Background noise measured on the recorded virtual-cable output (synthetic speech + fan noise +
  keyboard clicks): **Low −8.7 dB, Medium −24.4 dB, Strong −31.5 dB**; speech level within ±1.4 dB.
- Pitch on recorded speech: Deep (−4 st) ratio 0.793 vs 0.794 expected, Very deep 0.634 vs 0.630,
  Female-style 1.321 vs 1.335, Chipmunk 2.000 vs 2.000.
- When the PulseAudio device raised an I/O error, the engine switched to *Recovering* and resumed
  automatically.
- Soundboard clip mixing, before/after recording, scope data and clean stop were exercised.

### The real desktop app

The release build of the desktop app (`target/release/voice-studio`, Tauri + WebKitGTK on Linux) was
launched on a virtual X display with the same PulseAudio virtual cable. With settings pre-selecting
the test microphone, *CABLE Input* and the headphones sink, it auto-started processing; the Studio page
showed live meters, waveform, VAD and latency/CPU from the real engine, the Deep voice was applied,
and recording the cable's *output* side (what Discord would capture) gave the processed voice at
−29 dBFS RMS. Clicking *Strong* in the UI changed the engine and was persisted to `settings.json`.
The ALSA→PulseAudio bridge raised two transient I/O errors at start-up; the engine recovered by itself
and the UI showed the *device lost / reconnected* notifications (`docs/screenshots/`).

Speech used for these tests was synthesized (espeak-ng + a glottal-pulse/formant model), not a human
voice recorded through a real microphone.

## Not verified yet (needs a Windows 10/11 PC)

- Running the installed app on real Windows hardware with a physical microphone.
- Routing into the real **VB-CABLE** driver and being heard in **Discord / OBS / Zoom / Teams / games**.
- WASAPI-specific behaviour: requested buffer sizes (Low-latency 128 frames may be rounded up by the
  shared-mode engine), device unplug/replug recovery on WASAPI, Bluetooth headsets.
- Global shortcuts and push-to-talk release events on Windows (implemented with
  `tauri-plugin-global-shortcut`, which reports press and release on Windows).
- System tray behaviour, single-instance focus, NSIS/MSI install/uninstall flows, WebView2 bootstrap.
- Subjective audio quality of every preset with real voices (the presets were tuned by measurement,
  not by listening tests).

## Known limitations

- **Latency** is higher than tools that skip neural noise suppression: RNNoise adds 20 ms, the
  steady-noise filter 10.7 ms (Medium/Strong) and the pitch shifter 16–21 ms when a voice shifts pitch.
- **Virtual microphone** depends on the external VB-CABLE driver (by design; Voice Studio does not ship
  or silently install drivers).
- **Stereo effects** (chorus/flanger/phaser/delay/reverb width, stereo widener) partially collapse in
  apps that capture mono (e.g. Discord).
- **Global shortcuts** reserve the key combination system-wide while registered (Windows
  `RegisterHotKey` semantics) and are not delivered from elevated (administrator) windows unless
  Voice Studio also runs elevated.
- **Soundboard into the call** requires processing to be running; private previews work any time.
- **Not code-signed**: Windows SmartScreen will warn on first launch.
- **No AI voice cloning / neural voice conversion**: voices are produced with DSP (pitch/formant,
  filters, modulation, reverb, etc.).
- Exclusive-mode WASAPI and ASIO are not used (shared mode only).
- The first audio callback after starting performs a one-time allocation inside the RNNoise FFT crate.

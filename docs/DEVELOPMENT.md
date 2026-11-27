# Development guide

## Prerequisites

| Tool | Version | Notes |
|---|---|---|
| Rust | stable ≥ 1.87 (tested with 1.97 and 1.100) | `rustup default stable` |
| Node.js | 22 LTS | npm 10 |
| Windows | 10/11 x64 | MSVC build tools (*Desktop development with C++*) and WebView2 |

Linux (development/CI only) additionally needs:
`libwebkit2gtk-4.1-dev libasound2-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev`.

## Commands

```bash
npm ci                     # install frontend dependencies
npm run tauri dev          # run the desktop app (Vite dev server + Rust backend, hot reload)
npm run dev                # UI only in a browser (clearly labelled preview backend, no audio)

npm run tauri build                         # release build + NSIS & MSI installers (Windows)
npx tauri build --bundles nsis              # only the .exe installer
npx tauri build --no-bundle                 # only target/release/voice-studio(.exe)
```

Installers are written to `target/release/bundle/nsis/` and `target/release/bundle/msi/`.

## Quality gates (all run in CI)

```bash
# Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Frontend
npm run typecheck
npm run lint
npm run format:check
npm test
npm run build

# Dependency licenses (Rust + npm), writes THIRD_PARTY_NOTICES.md with --write
npm run licenses
```

The Rust workspace build embeds the compiled frontend (`dist/`), so run `npm run build` once before
`cargo build -p voice-studio` / `cargo clippy --workspace`.

## Useful developer tools

```bash
# List audio devices and VB-CABLE detection exactly as the app sees them
cargo run -p vs-engine --example list_devices

# Process a file offline through the real DSP chain (any preset / noise mode)
cargo run --release -p vs-engine --example process_file -- in.wav out.wav --preset deep --noise strong

# CPU benchmark of every preset (real-time factor)
cargo run --release -p vs-engine --example bench

# Live smoke test of the streaming path with real devices (names as listed above)
cargo run --release -p vs-engine --example live_smoke -- \
  --input "Microphone (USB Audio Device)" \
  --virtual "CABLE Input (VB-Audio Virtual Cable)" \
  --monitor "Headphones (USB Headset)" --preset robot --noise strong --seconds 10
```

## Test overview

| Suite | What it covers |
|---|---|
| `vs-dsp` unit tests (63) | Biquads vs analytic response, gate/expander/compressor/limiter/de-esser/AGC behaviour, RNNoise latency & alignment, noise reduction per mode on pink/fan/hum/keyboard noise, speech-level preservation, Wiener reconstruction, pitch accuracy (±3 %), formant movement, robot pitch, resampler (identity, 44.1→48 k, anti-aliasing, drift), effects (echo timing, reverb decay, filters), presets (20, all finite, audibly different), parameter JSON compatibility. |
| `vs-dsp` real-time safety (2) | A counting global allocator proves `set_params` + `process` never allocate/free for every preset and noise mode. |
| `vs-engine` (33) | VB-CABLE name detection & pairing, routing/feedback-loop validation, device enumeration, soundboard mixer (gain, routing, stealing, fade-out, disposal off the audio thread), WAV/MP3 decoding errors, clock-drift compensation simulated for 60 s at ±300 ppm and 44.1/96 kHz, full audio-thread processor (virtual/monitor buses, mute, push-to-talk, soundboard while muted, recording before/after, feedback protection, master limiter, live parameter updates). |
| `voice-studio` (14) | Settings persistence/corruption recovery, preset apply/save/update/delete/import/export, preset cycling, hotkey toggles, soundboard import/update/delete/profiles, game profiles, full backup restore, diagnostics. |
| Frontend (12) | Arabic/English dictionaries complete and consistent, every preset/profile/error/routing code translated, hotkey accelerator conversion, formatting helpers. |

## Code map

- `crates/vs-dsp/src/chain.rs` — the full per-sample processing chain and `DspParams` application.
- `crates/vs-dsp/src/spectral.rs` — pitch/formant/robot/whisper engine.
- `crates/vs-dsp/src/denoise.rs`, `wiener.rs` — noise suppression.
- `crates/vs-engine/src/engine.rs` — stream lifecycle, recovery, preview player.
- `crates/vs-engine/src/processor.rs` — code running in the input callback.
- `crates/vs-engine/src/output.rs` — output callbacks with drift compensation.
- `src-tauri/src/core.rs` — application logic (presets, soundboard, profiles, diagnostics).
- `src-tauri/src/commands.rs` — every command exposed to the UI.
- `src/lib/api.ts` — typed frontend bridge; `src/lib/store.ts` — UI state.

## Adding a voice preset

1. Add it to `builtin_presets()` in `crates/vs-dsp/src/presets.rs` (category + icon + `VoiceSettings`).
2. Add `preset.<id>` and `presetDesc.<id>` strings in **both** languages in `src/lib/i18n.ts`.
3. Regenerate the browser-preview fixture:
   `VS_FIXTURE=$PWD/src/lib/fixtures/bootstrap.json cargo test -p voice-studio dump_bootstrap_fixture -- --ignored`
4. `cargo test` and `npm test` verify the preset is processed cleanly and translated.

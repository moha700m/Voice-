<div align="center">

<img src="assets/icon.png" width="112" alt="Voice Studio icon" />

# Voice Studio

**Real-time voice changer, AI noise suppression and soundboard for Windows 10/11 (64-bit).**
Works with Discord, OBS, Zoom, Teams and games through a virtual microphone (VB-CABLE).

**مغيّر صوت فوري، وإزالة ضوضاء بالذكاء الاصطناعي، ولوحة أصوات لويندوز 10/11 (64-بت).**
يعمل مع ديسكورد وOBS وزووم وتيمز والألعاب عبر ميكروفون افتراضي (VB-CABLE).

</div>

<p align="center">
  <img src="docs/screenshots/studio-ar.png" width="49%" alt="Studio (Arabic, real app)" />
  <img src="docs/screenshots/studio-en-preview.png" width="49%" alt="Studio (English)" />
</p>

---

## العربية — نظرة سريعة

- **إزالة ضوضاء حقيقية**: شبكة RNNoise العصبية + مرشّح Wiener للضوضاء الثابتة + إسكات ما بين الكلمات بكشف الصوت (VAD)، بأربعة أوضاع: إيقاف / منخفض / متوسط / قوي، مع إعدادات متقدمة (بوابة ضوضاء، موسِّع، ضبط مستوى تلقائي، معادل، مزيل صفير، ضاغط، محدِّد).
- **مغيّر صوت فوري**: 20 صوتًا جاهزًا (عميق، أنثوي، طفل، روبوت، فضائي، وحش، شيطان، راديو، هاتف، لاسلكي، مكبّر صوت، هيليوم، سنجاب، أنمي، إلكتروني، راوٍ، ألعاب…) مبنية على محرك طبقة ورنين (Formant) حقيقي، ومكتبة من 15 مؤثرًا يمكن دمجها.
- **لوحة أصوات** تُدمج في الميكروفون الافتراضي ليسمعها الجميع، مع فئات واختصارات ومستوى لكل صوت وملفات للوحة.
- **ميكروفون افتراضي** عبر تعريف VB-CABLE المجاني (يُثبّته المستخدم بنفسه) مع مساعد إعداد وكشف تلقائي ومنع حلقات الصفير.
- **اختصارات عامة** تعمل داخل الألعاب، و«اضغط للتحدث»، وملفات لكل لعبة/تطبيق، وتصدير/استيراد.
- **واجهة عربية (من اليمين لليسار) وإنجليزية** بتصميم داكن احترافي.

👉 التشغيل والتثبيت: [docs/INSTALL.md](docs/INSTALL.md) — حل المشكلات: [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md)

---

## Features

| Area | What it does |
|---|---|
| **Noise cancellation** | RNNoise neural suppression (pure-Rust `nnnoiseless`), a minimum-statistics Wiener post-filter for steady noise (fans, AC, hiss, hum) and VAD-driven attenuation between words (keyboard/mouse clicks). Modes **Off / Low / Medium / Strong** plus custom values. |
| **Mic enhancement** | High-pass, noise gate, downward expander, voice-gated AGC, 5-band EQ, dynamic de-esser, soft-knee compressor, look-ahead limiter. |
| **Voice changer** | Peak-locked phase-vocoder pitch shifting with independent **formant** control (cepstral envelope), robot (pulse-train vocoder) and whisper modes. 20 built-in presets, each a real processing chain. |
| **Effects library** | Pitch, robot ring-mod, distortion (3 shapes), bit crusher, radio/telephone/walkie/megaphone filter, 5-band EQ, bass, treble, chorus, flanger, phaser, echo, ping-pong delay, reverb, stereo widener — each with an on/off switch and its own controls. Global intensity. |
| **Virtual microphone** | Sends the processed voice to **CABLE Input (VB-Audio Virtual Cable)**; other apps pick **CABLE Output** as their microphone. Detects VB-CABLE, refuses feedback loops, warns about speaker monitoring. |
| **Monitoring** | Separate headphones output for hearing yourself, previews and soundboard; automatic feedback protection. |
| **Soundboard** | Import MP3/WAV/OGG/FLAC/M4A, categories, colors, per-sound volume and global shortcuts, stop-all, private preview, board profiles. Mixed into the virtual microphone. |
| **Gaming** | Global hotkeys (push-to-talk with press/release, mute, toggle noise suppression, toggle voice changer, next/previous voice, per-voice and per-sound keys, stop sounds), game/app profiles. |
| **Mic studio** | Device pickers, gain/volumes, live meters with peak hold, waveform + spectrum visualiser, 5-second before/after test recording (playback + WAV export). |
| **Reliability** | Lock-free, allocation-free audio path; adaptive drift-compensating resampling between devices; automatic recovery when a device disappears; performance profiles (Low latency / Balanced / Maximum stability); diagnostics screen. |
| **Local only** | Settings, presets, profiles and sounds are stored locally as JSON. No account, no cloud. Import/export and full backup. |
| **Languages** | Arabic (RTL) and English (LTR), switchable at runtime. |

## Quick start (users)

1. Download the installer (`Voice Studio_x.y.z_x64-setup.exe`) from the latest GitHub Actions run or release.
2. Install **VB-CABLE** from <https://vb-audio.com/Cable/> (run the setup as administrator, reboot).
3. Open Voice Studio → follow the setup assistant → press **Start processing**.
4. In Discord: *User Settings → Voice & Video → Input Device →* **CABLE Output (VB-Audio Virtual Cable)**, and turn off Discord's own noise suppression / echo cancellation / automatic gain.

Details: [docs/INSTALL.md](docs/INSTALL.md).

## Build from source (developers)

```bash
npm ci
npm run tauri dev          # run the app with hot reload
npm run tauri build        # Windows installers in target/release/bundle/{nsis,msi}
```

Requirements, tests and tooling: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). Architecture: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Project layout

```
crates/vs-dsp      Pure DSP (noise suppression, dynamics, pitch/formant, effects, resampler) + tests
crates/vs-engine   Real-time engine (cpal/WASAPI streams, routing, soundboard mixer, recovery) + tests
src-tauri          Desktop backend (Tauri 2 commands, storage, hotkeys, tray, diagnostics)
src                React + TypeScript + Tailwind UI (Arabic/English)
docs               Installation, troubleshooting, development and architecture docs
.github/workflows  CI (Linux + Windows, builds the NSIS/MSI installers) and release
```

## Status and honest limitations

See [docs/STATUS.md](docs/STATUS.md) for exactly what was verified, how, and what still needs testing on
real Windows hardware.

## Licenses

Third-party components and their licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
VB-CABLE is a separate product by VB-Audio Software and is **not** bundled or installed by Voice Studio.

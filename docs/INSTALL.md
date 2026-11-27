# Installing and using Voice Studio · التثبيت والاستخدام

## Requirements

- Windows 10 (1809 or newer) or Windows 11, 64-bit.
- Microsoft Edge **WebView2** runtime (already present on Windows 11 and up-to-date Windows 10; the
  installer downloads it automatically if missing).
- A microphone.
- Optional but needed for other apps to hear you: **VB-CABLE** virtual audio driver (free/donationware).

## 1. Install Voice Studio

Download one of the installers produced by the build (GitHub Actions → *CI* → *voice-studio-windows-installers*,
or a GitHub release):

| File | When to use |
|---|---|
| `Voice Studio_<version>_x64-setup.exe` | **Recommended.** Per-user install, no administrator rights, Arabic/English installer. |
| `Voice Studio_<version>_x64_en-US.msi` | Managed / enterprise deployment. |

The builds are not code-signed yet, so Windows SmartScreen may show *“Windows protected your PC”*.
Choose **More info → Run anyway** if you trust the build source.

## 2. Install the virtual microphone (VB-CABLE)

Windows only lets an app appear as a microphone through an audio driver. Voice Studio uses the
official VB-CABLE driver by VB-Audio. Voice Studio **never** installs drivers by itself.

1. Open <https://vb-audio.com/Cable/> and download the VB-CABLE driver package (ZIP).
2. Extract the ZIP. Right-click **VBCABLE_Setup_x64.exe → Run as administrator**.
3. Click **Install Driver**. Restart Windows when asked.
4. Two new devices appear:
   - **CABLE Input (VB-Audio Virtual Cable)** — a *playback* device. Voice Studio sends your processed voice here.
   - **CABLE Output (VB-Audio Virtual Cable)** — a *recording* device. Other apps use it as their microphone.

> Tip: do not set *CABLE Input* as your Windows default playback device, otherwise system sounds
> will be sent to your microphone.

## 3. First run

The **setup assistant** opens automatically (it can be reopened from *Studio → Setup assistant* or
*Settings → Audio devices*):

1. **Microphone** — choose your microphone and speak; the meter must move.
2. **Virtual microphone** — Voice Studio detects VB-CABLE and selects *CABLE Input*.
3. **Hear yourself (optional)** — pick your headphones. Avoid speakers (echo/feedback).
4. **Use it in your apps** — instructions below.
5. Press **Start processing**.

## 4. Select the virtual microphone in your apps

| App | Setting |
|---|---|
| **Discord** | User Settings → Voice & Video → **Input Device: CABLE Output (VB-Audio Virtual Cable)**. Turn **off** Discord's *Noise Suppression*, *Echo Cancellation* and *Automatic Gain Control* so your voice is not processed twice. Set *Input Sensitivity* to automatic or low. |
| **OBS Studio** | Settings → Audio → Mic/Auxiliary Audio → **CABLE Output**. |
| **Zoom** | Settings → Audio → Microphone → **CABLE Output**. Set *Background noise suppression* to *Low*. |
| **Microsoft Teams** | Settings → Devices → Microphone → **CABLE Output**. Set noise suppression to *Off/Low*. |
| **Games** | Choose **CABLE Output** in the game's voice-chat settings, or set it as the Windows *Default communication device* (Sound settings → More sound settings → Recording). |

## 5. Daily use

- **Studio** — start/stop, noise mode (Off/Low/Medium/Strong), current voice, volumes, monitoring,
  virtual-mic status, before/after test, advanced settings.
- **Voice Effects** — pick one of 20 voices, adjust pitch/formant/bass/treble/reverb/echo/distortion/
  clarity/intensity, combine effects, save as your own preset.
- **Soundboard** — import sounds, play them into your microphone (others hear them), preview privately,
  assign shortcuts.
- **My Presets** — your voices and game/app profiles (import/export).
- **Settings** — devices, performance profile, global shortcuts (push-to-talk), language, backup,
  diagnostics.

Closing the window keeps Voice Studio running in the system tray (configurable). Use the tray menu
to mute or quit.

## Where data is stored

- Settings, presets, profiles: `%APPDATA%\app.voicestudio.desktop\` (`settings.json`, `presets.json`,
  `profiles.json`, `soundboard.json`).
- Imported sounds and the log file: same folder (`sounds\`,
  `voice-studio.log`).

Uninstalling from *Settings → Apps* removes the program; your data folders are kept unless you delete them.

---

## بالعربية

1. نزّل ملف التثبيت `Voice Studio_<الإصدار>_x64-setup.exe` وشغّله (لا يحتاج صلاحيات المسؤول). إذا ظهر تحذير SmartScreen فاختر «مزيد من المعلومات ← التشغيل على أي حال».
2. ثبّت **VB-CABLE** من <https://vb-audio.com/Cable/>: فُكّ الضغط، ثم شغّل `VBCABLE_Setup_x64.exe` كمسؤول، واضغط **Install Driver** وأعد تشغيل ويندوز.
3. افتح Voice Studio واتبع **مساعد الإعداد**، ثم اضغط **بدء المعالجة**.
4. في **ديسكورد**: إعدادات المستخدم ← الصوت والفيديو ← جهاز الإدخال ← **CABLE Output (VB-Audio Virtual Cable)**، وأوقف إلغاء الضوضاء وإلغاء الصدى والتحكم التلقائي في المستوى داخل ديسكورد.
5. في **OBS / زووم / تيمز / الألعاب** اختر **CABLE Output** كميكروفون.

تُحفظ الإعدادات محليًا في `%APPDATA%\app.voicestudio.desktop\` والأصوات وملف السجل في المجلد نفسه. لا يلزم أي حساب أو اتصال بالإنترنت.

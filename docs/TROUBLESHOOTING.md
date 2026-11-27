# Troubleshooting · حل المشكلات

Start with **Settings → Diagnostics → Run checks**. It lists the active streams (device, sample rate,
format, buffer), real-time health (DSP load, dropouts, buffer fill, clock drift), detected devices,
VB-CABLE status and concrete findings. **Copy report** puts everything (plus the log path) on the
clipboard for bug reports.

## Nobody hears me in Discord / the game

1. Is processing running? The Studio power button must say *Stop processing* and the status dot is green.
2. *Studio → Virtual microphone* must show **Ready**. If it says *Not selected*, choose
   **CABLE Input (VB-Audio Virtual Cable)** in *Settings → Audio devices → Virtual microphone*.
3. In Discord the **Input Device** must be **CABLE Output** (not CABLE Input, not your real mic).
4. Use Discord's *Let's Check* mic test: you should hear your processed voice.
5. Check you are not **muted** (sidebar) and, if push-to-talk is enabled in Voice Studio, that you
   are holding the key.

## “VB-CABLE not installed” although I installed it

- Restart Windows after installing the driver.
- Make sure you ran `VBCABLE_Setup_x64.exe` **as administrator** and clicked *Install Driver*.
- Open *Windows Sound settings* (Settings → Audio devices → *Windows sound settings*) and check that
  *CABLE Input* (playback) and *CABLE Output* (recording) exist and are enabled.
- Press **Check again** in the setup assistant or **Refresh** in Settings → Audio devices.

## The microphone level does not move

- Windows privacy: *Settings → Privacy & security → Microphone* → allow desktop apps
  (button *Microphone privacy settings* in Voice Studio).
- Choose the right device in *Settings → Audio devices → Microphone*; try *Microphone channel →
  Left/Right* for interfaces that put the mic on one channel only.
- Another app may hold the microphone in **exclusive mode**: Windows Sound settings → device
  properties → Advanced → untick *Allow applications to take exclusive control*.

## “Unsafe routing / feedback loop”

You selected **CABLE Output** as your microphone while sending to **CABLE Input**. That would loop
your voice back into itself, so Voice Studio refuses to start. Select your real microphone.

## Echo, howling or my voice repeats

- You are monitoring through **speakers**: switch *Hear myself* off or use headphones.
  Feedback protection turns monitoring off automatically when it detects sustained clipping.
- Discord/Zoom/Teams are also processing the voice: disable their noise suppression, echo
  cancellation and automatic gain.
- Do not set *CABLE Input* as the Windows default playback device.

## Crackles, dropouts or robotic artifacts on a normal voice

- *Settings → Performance* → **Maximum stability** (bigger buffers).
- Check *Diagnostics → Dropouts*: increasing numbers mean the PC is not delivering audio in time
  (CPU spikes, power saving). Use a *High performance* power plan; close heavy background apps.
- Set every device (mic, CABLE Input/Output, headphones) to **48000 Hz** in Windows Sound settings →
  device properties → Advanced; this avoids extra resampling.
- Bluetooth headsets switch to a low-quality “hands-free” mode while their microphone is used —
  prefer a wired/USB mic.

## Latency feels high

Every stage adds a little delay: noise suppression ~20 ms (RNNoise), steady-noise filter ~11 ms
(Medium/Strong), pitch/formant shifting ~21 ms (16 ms in *Low latency*), plus device buffers.

- *Settings → Performance* → **Low latency**.
- Use **Low** noise mode (no steady-noise filter) if you do not need Medium/Strong.
- Voices without pitch/formant change (Natural, Radio, Telephone, Megaphone, Gaming, Electronic)
  have no pitch-shifter delay.
- The current estimate is shown at the top of the window and in Diagnostics.

## Soundboard sounds are not heard by others

- Processing must be running (sounds are mixed into the virtual microphone).
- Check *Soundboard volume* (Studio or Soundboard page) and the sound's own volume (edit ✎).
- Previews (🎧) are intentionally **only for you**.

## A global shortcut does not work

- *Settings → Shortcuts* lists keys that could not be registered — usually because another program
  (Discord, game overlay, recording software) already reserved the same combination. Pick another.
- While registered, Windows reserves the key system-wide for Voice Studio.
- Keys pressed inside apps running **as administrator** are not visible to non-admin apps (Windows
  security). Run Voice Studio as administrator only if you need shortcuts in such games.

## The device was unplugged

Voice Studio switches to *Reconnecting device…* and retries automatically every ~2 seconds. When the
device returns, processing resumes. If the device id changed, it is matched again by name.

## Logs

`%APPDATA%\app.voicestudio.desktop\voice-studio.log` (rotated at 1 MB). Shown in Diagnostics.

---

## بالعربية (ملخص)

- **لا يسمعني أحد**: تأكد أن المعالجة تعمل، وأن «الميكروفون الافتراضي» = CABLE Input، وأن ديسكورد يستخدم **CABLE Output** كجهاز إدخال، وأنك غير مكتوم.
- **VB-CABLE غير مكتشف**: أعد تشغيل ويندوز بعد التثبيت كمسؤول، ثم اضغط «إعادة الفحص».
- **المؤشر لا يتحرك**: اسمح للتطبيقات بالوصول إلى الميكروفون من إعدادات الخصوصية، واختر الجهاز الصحيح.
- **صدى أو صفير**: لا تسمع صوتك عبر مكبرات الصوت، وأوقف معالجة الصوت داخل ديسكورد/زووم.
- **تقطّع**: اختر «أقصى ثبات» من إعدادات الأداء واضبط كل الأجهزة على 48000 هرتز.
- **تأخير ملحوظ**: اختر «أقل تأخير» أو وضع ضوضاء «منخفض»، فالأصوات بدون تغيير طبقة لا تضيف تأخير المحرك.
- **الاختصار لا يعمل**: قد يكون محجوزًا من برنامج آخر؛ تظهر التفاصيل في تبويب الاختصارات.
- ملف السجل: `%APPDATA%\app.voicestudio.desktop\voice-studio.log`.

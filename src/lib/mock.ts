// Browser-preview backend. Used ONLY when the UI runs outside the desktop app (plain `vite`), so the
// interface can be developed and reviewed without Windows. It does not process audio; the UI shows
// a permanent "browser preview" banner while it is active. The desktop app never loads this module.

import fixture from './fixtures/bootstrap.json';
import type {
  AppSettings,
  Bootstrap,
  DeviceInfo,
  EngineStatus,
  GameProfile,
  MeterFrame,
  SoundEntry,
  UserPreset,
} from './types';

const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;

const dev = (id: string, name: string, extra: Partial<DeviceInfo> = {}): DeviceInfo => ({
  id,
  name,
  isDefault: false,
  virtualKind: null,
  deviceType: 'unknown',
  defaultSampleRate: 48000,
  channels: 2,
  sampleFormat: 'f32',
  supports48k: true,
  ...extra,
});

const state: Bootstrap = clone(fixture as unknown as Bootstrap);
state.devices = {
  host: 'Preview',
  inputs: [
    dev('in-1', 'Microphone (USB Audio Device)', { isDefault: true, deviceType: 'microphone', channels: 1 }),
    dev('in-2', 'Headset Microphone (HyperX Cloud II)', { deviceType: 'headset' }),
    dev('in-3', 'CABLE Output (VB-Audio Virtual Cable)', { virtualKind: 'vb_cable' }),
  ],
  outputs: [
    dev('out-1', 'Speakers (Realtek(R) Audio)', { isDefault: true, deviceType: 'speaker' }),
    dev('out-2', 'Headphones (HyperX Cloud II)', { deviceType: 'headphones' }),
    dev('out-3', 'CABLE Input (VB-Audio Virtual Cable)', { virtualKind: 'vb_cable' }),
  ],
  virtualCable: { installed: true, playbackDevice: null, recordingDevice: null },
};
state.devices.virtualCable.playbackDevice = state.devices.outputs[2];
state.devices.virtualCable.recordingDevice = state.devices.inputs[2];
state.app = { version: state.app.version, configDir: '(preview)', dataDir: '(preview)', os: 'browser' };
state.soundboard.categories = [
  { id: 'c1', name: 'Memes' },
  { id: 'c2', name: 'Stream' },
];
const sound = (
  id: string,
  name: string,
  cat: string | null,
  color: string,
  duration: number,
): SoundEntry => ({
  id,
  name,
  file: `${id}.mp3`,
  category: cat,
  volume: 1,
  hotkey: null,
  color,
  duration,
});
state.soundboard.sounds = [
  sound('s1', 'Air horn', 'c1', 'violet', 2.1),
  sound('s2', 'Applause', 'c2', 'cyan', 4.8),
  sound('s3', 'Drum roll', 'c2', 'amber', 3.2),
  sound('s4', 'Victory', 'c1', 'emerald', 5.5),
  sound('s5', 'Wow', null, 'rose', 1.2),
];

const listeners = new Map<string, Set<(p: unknown) => void>>();
function emit(event: string, payload: unknown) {
  listeners.get(event)?.forEach((cb) => cb(payload));
}

export function mockListen(event: string, cb: (p: unknown) => void): () => void {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event)!.add(cb);
  return () => listeners.get(event)?.delete(cb);
}

const stopped: EngineStatus = clone(state.status);
let running = false;
let t = 0;
setInterval(() => {
  t += 1;
  const level = running ? 0.25 + 0.2 * Math.abs(Math.sin(t / 9)) : 0;
  const frame: MeterFrame = {
    running,
    inputPeak: level * 1.2,
    inputRms: level * 0.5,
    outputPeak: level,
    outputRms: level * 0.45,
    vad: running ? 0.8 : 0,
    voiceActive: running && Math.sin(t / 9) > 0,
    compressorGrDb: running ? -3 : 0,
    limiterGrDb: 0,
    agcGainDb: 0,
    dspLoad: running ? 0.03 : 0,
    latencyMs: running ? 48 : 0,
    micOpen: !state.settings.muted,
    pttPressed: false,
    recording: 0,
    waveform: Array.from({ length: 192 }, (_, i) => {
      const v = running ? Math.sin(i / 3 + t / 2) * level * (0.6 + 0.4 * Math.sin(i / 17)) : 0;
      return i % 2 === 0 ? -Math.abs(v) : Math.abs(v);
    }),
    spectrum: Array.from({ length: 40 }, (_, i) =>
      running ? Math.max(0, 0.75 - i / 60 + 0.15 * Math.sin(i / 2 + t / 3)) : 0,
    ),
    playing: [],
  };
  emit('meters', frame);
}, 50);

function settingsChanged(): AppSettings {
  return clone(state.settings);
}

export async function mockInvoke<T>(cmd: string, a: Record<string, unknown>): Promise<T> {
  const r = (v: unknown) => v as T;
  switch (cmd) {
    case 'bootstrap':
      return r(clone(state));
    case 'list_audio_devices':
      return r(clone(state.devices));
    case 'start_engine': {
      running = true;
      const s: EngineStatus = {
        ...stopped,
        state: 'running',
        input: {
          deviceName: state.devices.inputs[0].name,
          deviceId: 'in-1',
          sampleRate: 48000,
          channels: 1,
          sampleFormat: 'f32',
          bufferFrames: 480,
        },
        virtualOutput: state.settings.audio.virtualOutput
          ? {
              deviceName: state.settings.audio.virtualOutput.name,
              deviceId: state.settings.audio.virtualOutput.id,
              sampleRate: 48000,
              channels: 2,
              sampleFormat: 'f32',
              bufferFrames: 480,
            }
          : null,
      };
      state.status = s;
      emit('engine-status', s);
      return r(s);
    }
    case 'stop_engine':
      running = false;
      state.status = clone(stopped);
      emit('engine-status', state.status);
      return r(state.status);
    case 'engine_status':
      return r(state.status);
    case 'update_audio':
      state.settings.audio = a.prefs as AppSettings['audio'];
      return r(state.status);
    case 'update_mic':
      state.settings.mic = a.mic as AppSettings['mic'];
      return r(undefined);
    case 'update_voice':
      state.settings.voice = a.voice as AppSettings['voice'];
      return r(undefined);
    case 'set_noise_mode':
      state.settings.mic.noise.mode = a.mode as AppSettings['mic']['noise']['mode'];
      return r(settingsChanged());
    case 'set_voice_enabled':
      state.settings.voice.enabled = a.enabled as boolean;
      return r(settingsChanged());
    case 'set_muted':
      state.settings.muted = a.muted as boolean;
      return r(settingsChanged());
    case 'set_language':
      state.settings.language = a.language as AppSettings['language'];
      return r(settingsChanged());
    case 'complete_wizard':
      state.settings.wizardCompleted = true;
      return r(settingsChanged());
    case 'set_hotkeys':
      state.settings.hotkeys = a.hotkeys as AppSettings['hotkeys'];
      return r({ settings: settingsChanged(), errors: [] });
    case 'refresh_hotkeys':
      return r([]);
    case 'apply_preset': {
      const id = a.id as string;
      const b = state.builtinPresets.find((p) => `builtin:${p.id}` === id);
      const u = state.userPresets.find((p) => `user:${p.id}` === id);
      const voice = b?.voice ?? u?.voice;
      if (!voice) throw { code: 'not_found', message: 'unknown preset' };
      state.settings.voice = { activePreset: id, enabled: true, settings: clone(voice) };
      return r(clone(state.settings.voice));
    }
    case 'save_user_preset': {
      const p: UserPreset = {
        id: `p${Date.now()}`,
        name: a.name as string,
        icon: a.icon as string,
        basedOn: (a.basedOn as string) ?? null,
        voice: clone(a.voice as UserPreset['voice']),
        createdAt: Date.now(),
      };
      state.userPresets.push(p);
      state.settings.voice.activePreset = `user:${p.id}`;
      return r(p);
    }
    case 'update_user_preset': {
      const p = a.preset as UserPreset;
      state.userPresets = state.userPresets.map((x) => (x.id === p.id ? p : x));
      return r(p);
    }
    case 'delete_user_preset':
      state.userPresets = state.userPresets.filter((p) => p.id !== a.id);
      return r(undefined);
    case 'update_sound': {
      const s = a.sound as SoundEntry;
      state.soundboard.sounds = state.soundboard.sounds.map((x) => (x.id === s.id ? s : x));
      return r(s);
    }
    case 'delete_sound':
      state.soundboard.sounds = state.soundboard.sounds.filter((s) => s.id !== a.id);
      return r(undefined);
    case 'play_sound':
      if (!running) throw { code: 'not_running', message: 'not running' };
      return r(undefined);
    case 'add_category': {
      const c = { id: `c${Date.now()}`, name: a.name as string };
      state.soundboard.categories.push(c);
      return r(c);
    }
    case 'save_profile': {
      const p: GameProfile = {
        ...clone(state.builtinProfiles[0]),
        id: `g${Date.now()}`,
        name: a.name as string,
        icon: a.icon as string,
        mic: clone(state.settings.mic),
        voice: clone(state.settings.voice),
      };
      state.profiles.push(p);
      return r(p);
    }
    case 'apply_profile': {
      const p = [...state.builtinProfiles, ...state.profiles].find((x) => x.id === a.id);
      if (p) {
        state.settings.mic = clone(p.mic);
        state.settings.voice = clone(p.voice);
        state.settings.activeProfile = p.id;
      }
      return r(settingsChanged());
    }
    case 'delete_profile':
      state.profiles = state.profiles.filter((p) => p.id !== a.id);
      return r(undefined);
    case 'engine_stats':
    case 'diagnostics':
      return r({
        app: state.app,
        devices: state.devices,
        status: state.status,
        stats: {
          dspLoad: 0.03,
          dspLoadPeak: 0.06,
          dspLatencyMs: 32,
          totalLatencyMs: running ? 52 : 0,
          inputCallbacks: 0,
          virtualUnderruns: 0,
          monitorUnderruns: 0,
          virtualOverruns: 0,
          monitorOverruns: 0,
          virtualFillMs: 12,
          monitorFillMs: 12,
          virtualTargetMs: 16,
          monitorTargetMs: 16,
          virtualDriftPpm: 0,
          monitorDriftPpm: 0,
          streamErrors: 0,
          feedbackTrips: 0,
        },
        issues: [],
        hotkeyErrors: [],
        soundCount: state.soundboard.sounds.length,
        presetCount: state.userPresets.length,
        profileCount: state.profiles.length,
      });
    case 'log_path':
      return r('(preview)');
    default:
      // Everything else (file dialogs, previews, recording) needs the desktop app.
      throw { code: 'preview', message: 'Not available in the browser preview.' };
  }
}

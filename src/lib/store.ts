import { create } from 'zustand';
import { api, on, isTauri } from './api';
import { hasKey, translate, type I18nKey } from './i18n';
import { pushFrame } from './meters';
import type {
  ApiError,
  AppInfo,
  AppSettings,
  AudioPrefs,
  BuiltinPreset,
  DeviceList,
  EngineStatus,
  GameProfile,
  HotkeyError,
  HotkeySettings,
  Language,
  MeterFrame,
  MicSettings,
  NoiseMode,
  SoundboardData,
  UserPreset,
  VoiceSettings,
  VoiceState,
} from './types';

export type Page = 'studio' | 'voices' | 'soundboard' | 'presets' | 'settings';
export type SettingsTab =
  'devices' | 'performance' | 'hotkeys' | 'general' | 'backup' | 'diagnostics' | 'about';

export interface Toast {
  id: number;
  kind: 'info' | 'success' | 'warning' | 'error';
  text: string;
}

const EMPTY_STATUS: EngineStatus = {
  state: 'stopped',
  message: null,
  errorCode: null,
  input: null,
  virtualOutput: null,
  monitor: null,
  profile: 'balanced',
  issues: [],
};

// Coalesce rapid updates (slider drags) into at most one backend call per interval.
const timers = new Map<string, { timer: number | null; last: number; pending: (() => void) | null }>();
function throttled(key: string, ms: number, fn: () => void) {
  const now = Date.now();
  const entry = timers.get(key) ?? { timer: null, last: 0, pending: null };
  timers.set(key, entry);
  if (now - entry.last >= ms && entry.timer === null) {
    entry.last = now;
    fn();
    return;
  }
  entry.pending = fn;
  if (entry.timer === null) {
    entry.timer = window.setTimeout(
      () => {
        entry.timer = null;
        entry.last = Date.now();
        const p = entry.pending;
        entry.pending = null;
        p?.();
      },
      Math.max(0, ms - (now - entry.last)),
    );
  }
}

export function applyDocumentLanguage(lang: Language) {
  document.documentElement.lang = lang;
  document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
}

interface Store {
  ready: boolean;
  loadError: string | null;
  page: Page;
  settingsTab: SettingsTab;
  settings: AppSettings | null;
  builtinPresets: BuiltinPreset[];
  userPresets: UserPreset[];
  soundboard: SoundboardData;
  profiles: GameProfile[];
  builtinProfiles: GameProfile[];
  devices: DeviceList | null;
  status: EngineStatus;
  app: AppInfo | null;
  wizardOpen: boolean;
  toasts: Toast[];
  hotkeyErrors: HotkeyError[];
  recordingReady: boolean;
  engineBusy: boolean;

  init(): Promise<void>;
  setPage(p: Page): void;
  openSettings(tab: SettingsTab): void;
  setWizardOpen(open: boolean): void;
  toast(kind: Toast['kind'], text: string): void;
  dismissToast(id: number): void;
  reportError(e: unknown): void;
  t(key: I18nKey, vars?: Record<string, string | number>): string;

  startEngine(): Promise<boolean>;
  stopEngine(): Promise<void>;
  toggleEngine(): Promise<void>;
  refreshDevices(): Promise<void>;

  patchAudio(patch: Partial<AudioPrefs>): void;
  setMic(mic: MicSettings): void;
  setNoiseMode(mode: NoiseMode): Promise<void>;
  setVoice(voice: VoiceState): void;
  patchVoiceSettings(fn: (v: VoiceSettings) => VoiceSettings): void;
  setVoiceEnabled(enabled: boolean): Promise<void>;
  applyPreset(id: string): Promise<void>;
  setMuted(muted: boolean): Promise<void>;
  setLanguage(lang: Language): Promise<void>;
  setHotkeys(h: HotkeySettings): Promise<void>;
  completeWizard(): Promise<void>;

  replaceSettings(s: AppSettings): void;
  setUserPresets(p: UserPreset[]): void;
  setSoundboard(s: SoundboardData): void;
  setProfiles(p: GameProfile[]): void;
}

export const useStore = create<Store>((set, get) => ({
  ready: false,
  loadError: null,
  page: 'studio',
  settingsTab: 'devices',
  settings: null,
  builtinPresets: [],
  userPresets: [],
  soundboard: { categories: [], sounds: [], profiles: [] },
  profiles: [],
  builtinProfiles: [],
  devices: null,
  status: EMPTY_STATUS,
  app: null,
  wizardOpen: false,
  toasts: [],
  hotkeyErrors: [],
  recordingReady: false,
  engineBusy: false,

  async init() {
    try {
      const b = await api.bootstrap();
      applyDocumentLanguage(b.settings.language);
      set({
        ready: true,
        settings: b.settings,
        builtinPresets: b.builtinPresets,
        userPresets: b.userPresets,
        soundboard: b.soundboard,
        profiles: b.profiles,
        builtinProfiles: b.builtinProfiles,
        devices: b.devices,
        status: b.status,
        app: b.app,
        wizardOpen: !b.settings.wizardCompleted,
      });
    } catch (e) {
      set({ loadError: (e as ApiError).message ?? String(e) });
      return;
    }
    await on<MeterFrame>('meters', pushFrame);
    await on<EngineStatus>('engine-status', (s) => {
      const prev = get().status.state;
      set({ status: s });
      if (s.state === 'recovering' && prev !== 'recovering')
        get().toast('warning', get().t('err.device_lost'));
      if (s.state === 'running' && prev === 'recovering') get().toast('success', get().t('toast.recovered'));
    });
    await on<AppSettings>('settings-changed', (s) => {
      applyDocumentLanguage(s.language);
      set({ settings: s });
    });
    await on<DeviceList>('devices-changed', (d) => set({ devices: d }));
    await on('recording-finished', () => set({ recordingReady: true }));
    await on('feedback-protection', () => get().toast('warning', get().t('toast.feedback')));
    await on<{ action: string; error: string | null }>('hotkey', (h) => {
      if (h.error) get().toast('error', get().t('toast.hotkeyFailed', { error: h.error }));
    });
    if (isTauri) {
      api
        .refreshHotkeys()
        .then((errors) => set({ hotkeyErrors: errors }))
        .catch(() => undefined);
    }
  },

  setPage: (page) => set({ page }),
  openSettings: (tab) => set({ page: 'settings', settingsTab: tab }),
  setWizardOpen: (wizardOpen) => set({ wizardOpen }),

  toast(kind, text) {
    const id = Date.now() + Math.random();
    set({ toasts: [...get().toasts.slice(-3), { id, kind, text }] });
    window.setTimeout(() => get().dismissToast(id), kind === 'error' ? 6500 : 4000);
  },
  dismissToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),

  reportError(e) {
    const err = e as ApiError;
    const key = `err.${err?.code}`;
    const text = hasKey(key) ? get().t(key) : (err?.message ?? get().t('err.unknown'));
    const detail = hasKey(key) && err?.message && err.code !== 'preview' ? ` (${err.message})` : '';
    get().toast('error', text + detail);
  },

  t(key, vars) {
    return translate(get().settings?.language ?? 'ar', key, vars);
  },

  async startEngine() {
    set({ engineBusy: true });
    try {
      const status = await api.startEngine();
      set({ status });
      return true;
    } catch (e) {
      get().reportError(e);
      return false;
    } finally {
      set({ engineBusy: false });
    }
  },

  async stopEngine() {
    set({ engineBusy: true });
    try {
      set({ status: await api.stopEngine() });
    } catch (e) {
      get().reportError(e);
    } finally {
      set({ engineBusy: false });
    }
  },

  async toggleEngine() {
    const s = get().status.state;
    if (s === 'running' || s === 'recovering') await get().stopEngine();
    else await get().startEngine();
  },

  async refreshDevices() {
    try {
      set({ devices: await api.listDevices() });
    } catch (e) {
      get().reportError(e);
    }
  },

  patchAudio(patch) {
    const s = get().settings;
    if (!s) return;
    const audio = { ...s.audio, ...patch };
    set({ settings: { ...s, audio } });
    const deviceChange =
      'input' in patch || 'virtualOutput' in patch || 'monitorOutput' in patch || 'profile' in patch;
    const send = () =>
      api
        .updateAudio(get().settings!.audio)
        .then((status) => set({ status }))
        .catch((e) => get().reportError(e));
    if (deviceChange) send();
    else throttled('audio', 60, send);
  },

  setMic(mic) {
    const s = get().settings;
    if (!s) return;
    set({ settings: { ...s, mic } });
    throttled('mic', 60, () => api.updateMic(get().settings!.mic).catch((e) => get().reportError(e)));
  },

  async setNoiseMode(mode) {
    const s = get().settings;
    if (!s) return;
    set({ settings: { ...s, mic: { ...s.mic, noise: { ...s.mic.noise, mode } } } });
    try {
      set({ settings: await api.setNoiseMode(mode) });
    } catch (e) {
      get().reportError(e);
    }
  },

  setVoice(voice) {
    const s = get().settings;
    if (!s) return;
    set({ settings: { ...s, voice } });
    throttled('voice', 60, () => api.updateVoice(get().settings!.voice).catch((e) => get().reportError(e)));
  },

  patchVoiceSettings(fn) {
    const s = get().settings;
    if (!s) return;
    get().setVoice({ ...s.voice, settings: fn(structuredClone(s.voice.settings)) });
  },

  async setVoiceEnabled(enabled) {
    const s = get().settings;
    if (!s) return;
    set({ settings: { ...s, voice: { ...s.voice, enabled } } });
    try {
      set({ settings: await api.setVoiceEnabled(enabled) });
    } catch (e) {
      get().reportError(e);
    }
  },

  async applyPreset(id) {
    try {
      const voice = await api.applyPreset(id);
      const s = get().settings!;
      set({ settings: { ...s, voice } });
    } catch (e) {
      get().reportError(e);
    }
  },

  async setMuted(muted) {
    const s = get().settings;
    if (!s) return;
    set({ settings: { ...s, muted } });
    try {
      set({ settings: await api.setMuted(muted) });
    } catch (e) {
      get().reportError(e);
    }
  },

  async setLanguage(lang) {
    applyDocumentLanguage(lang);
    const s = get().settings;
    if (s) set({ settings: { ...s, language: lang } });
    try {
      set({ settings: await api.setLanguage(lang) });
    } catch (e) {
      get().reportError(e);
    }
  },

  async setHotkeys(h) {
    const s = get().settings;
    if (!s) return;
    set({ settings: { ...s, hotkeys: h } });
    try {
      const r = await api.setHotkeys(h);
      set({ settings: r.settings, hotkeyErrors: r.errors });
    } catch (e) {
      get().reportError(e);
    }
  },

  async completeWizard() {
    try {
      set({ settings: await api.completeWizard(), wizardOpen: false });
    } catch (e) {
      get().reportError(e);
      set({ wizardOpen: false });
    }
  },

  replaceSettings: (settings) => {
    applyDocumentLanguage(settings.language);
    set({ settings });
  },
  setUserPresets: (userPresets) => set({ userPresets }),
  setSoundboard: (soundboard) => set({ soundboard }),
  setProfiles: (profiles) => set({ profiles }),
}));

/** Translation hook bound to the current UI language. */
export function useT() {
  const lang = useStore((s) => s.settings?.language ?? 'ar');
  return (key: I18nKey, vars?: Record<string, string | number>) => translate(lang, key, vars);
}

export function useLang(): Language {
  return useStore((s) => s.settings?.language ?? 'ar');
}

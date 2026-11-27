// Typed bridge to the Rust backend. Audio never passes through here: only commands, settings and
// low-rate visualisation frames.
//
// When the UI is opened in a plain browser (`npm run dev` without Tauri) a clearly labelled preview
// backend is loaded instead (see mock.ts). It never runs inside the desktop app.

import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import type {
  ApiError,
  AppSettings,
  AudioPrefs,
  Bootstrap,
  Category,
  DeviceList,
  Diagnostics,
  EngineStatus,
  GameProfile,
  HotkeyError,
  HotkeySettings,
  ImportResult,
  Language,
  MicSettings,
  NoiseMode,
  SoundboardData,
  SoundboardProfile,
  SoundEntry,
  StatsSnapshot,
  UserPreset,
  VoiceSettings,
  VoiceState,
} from './types';

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

type MockModule = typeof import('./mock');
let mockModule: Promise<MockModule> | null = null;
const loadMock = () => (mockModule ??= import('./mock'));

export function normalizeError(e: unknown): ApiError {
  if (e && typeof e === 'object' && 'code' in e && 'message' in e) {
    return { code: String((e as ApiError).code), message: String((e as ApiError).message) };
  }
  return { code: 'unknown', message: e instanceof Error ? e.message : String(e) };
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) {
    try {
      return await tauriInvoke<T>(cmd, args);
    } catch (e) {
      throw normalizeError(e);
    }
  }
  const m = await loadMock();
  try {
    return await m.mockInvoke<T>(cmd, args ?? {});
  } catch (e) {
    throw normalizeError(e);
  }
}

export async function on<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  if (isTauri) {
    return tauriListen<T>(event, (e) => cb(e.payload));
  }
  const m = await loadMock();
  return m.mockListen(event, cb as (p: unknown) => void);
}

export const api = {
  bootstrap: () => call<Bootstrap>('bootstrap'),
  listDevices: () => call<DeviceList>('list_audio_devices'),
  startEngine: () => call<EngineStatus>('start_engine'),
  stopEngine: () => call<EngineStatus>('stop_engine'),
  engineStatus: () => call<EngineStatus>('engine_status'),
  engineStats: () => call<StatsSnapshot>('engine_stats'),

  updateAudio: (prefs: AudioPrefs) => call<EngineStatus>('update_audio', { prefs }),
  updateMic: (mic: MicSettings) => call<void>('update_mic', { mic }),
  updateVoice: (voice: VoiceState) => call<void>('update_voice', { voice }),
  setNoiseMode: (mode: NoiseMode) => call<AppSettings>('set_noise_mode', { mode }),
  setVoiceEnabled: (enabled: boolean) => call<AppSettings>('set_voice_enabled', { enabled }),
  setMuted: (muted: boolean) => call<AppSettings>('set_muted', { muted }),
  setLanguage: (language: Language) => call<AppSettings>('set_language', { language }),
  completeWizard: () => call<AppSettings>('complete_wizard'),
  setHotkeys: (hotkeys: HotkeySettings) =>
    call<{ settings: AppSettings; errors: HotkeyError[] }>('set_hotkeys', { hotkeys }),
  refreshHotkeys: () => call<HotkeyError[]>('refresh_hotkeys'),

  applyPreset: (id: string) => call<VoiceState>('apply_preset', { id }),
  saveUserPreset: (name: string, icon: string, basedOn: string | null, voice: VoiceSettings) =>
    call<UserPreset>('save_user_preset', { name, icon, basedOn, voice }),
  updateUserPreset: (preset: UserPreset) => call<UserPreset>('update_user_preset', { preset }),
  deleteUserPreset: (id: string) => call<void>('delete_user_preset', { id }),
  exportPresets: (path: string, ids: string[] | null) => call<number>('export_presets', { path, ids }),
  importPresets: (path: string) => call<UserPreset[]>('import_presets', { path }),

  importSounds: (paths: string[], category: string | null) =>
    call<ImportResult>('import_sounds', { paths, category }),
  updateSound: (sound: SoundEntry) => call<SoundEntry>('update_sound', { sound }),
  deleteSound: (id: string) => call<void>('delete_sound', { id }),
  playSound: (id: string) => call<void>('play_sound', { id }),
  stopSound: (id: string) => call<void>('stop_sound', { id }),
  stopAllSounds: () => call<void>('stop_all_sounds'),
  previewSound: (id: string) => call<void>('preview_sound', { id }),
  stopPreview: () => call<void>('stop_preview'),
  addCategory: (name: string) => call<Category>('add_category', { name }),
  renameCategory: (id: string, name: string) => call<void>('rename_category', { id, name }),
  deleteCategory: (id: string) => call<void>('delete_category', { id }),
  saveSoundboardProfile: (name: string) => call<SoundboardProfile>('save_soundboard_profile', { name }),
  loadSoundboardProfile: (id: string) => call<SoundboardData>('load_soundboard_profile', { id }),
  deleteSoundboardProfile: (id: string) => call<void>('delete_soundboard_profile', { id }),

  startTestRecording: (seconds: number) => call<void>('start_test_recording', { seconds }),
  playTestRecording: (which: 'before' | 'after') => call<void>('play_test_recording', { which }),
  saveTestRecording: (which: 'before' | 'after', path: string) =>
    call<void>('save_test_recording', { which, path }),

  saveProfile: (name: string, icon: string) => call<GameProfile>('save_profile', { name, icon }),
  applyProfile: (id: string) => call<AppSettings>('apply_profile', { id }),
  updateProfile: (profile: GameProfile) => call<GameProfile>('update_profile', { profile }),
  deleteProfile: (id: string) => call<void>('delete_profile', { id }),
  exportProfile: (id: string, path: string) => call<void>('export_profile', { id, path }),
  importProfile: (path: string) => call<GameProfile>('import_profile', { path }),
  exportAll: (path: string) => call<void>('export_all', { path }),
  importAll: (path: string) => call<AppSettings>('import_all', { path }),

  diagnostics: () => call<Diagnostics>('diagnostics'),
  logPath: () => call<string>('log_path'),
  openUrl: (url: string) => call<void>('open_url', { url }),
  openFolder: (which: 'data' | 'config' | 'sounds') => call<void>('open_folder', { which }),
  openSoundSettings: (which: 'sound' | 'privacy' | 'classic') => call<void>('open_sound_settings', { which }),
};

// ------------------------------------------------------------------ native file dialogs

export interface FileFilter {
  name: string;
  extensions: string[];
}

export async function pickFiles(filters: FileFilter[], multiple: boolean): Promise<string[]> {
  if (!isTauri) return [];
  const { open } = await import('@tauri-apps/plugin-dialog');
  const res = await open({ multiple, filters, directory: false });
  if (!res) return [];
  return Array.isArray(res) ? res : [res];
}

export async function pickSavePath(defaultPath: string, filters: FileFilter[]): Promise<string | null> {
  if (!isTauri) return null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  return save({ defaultPath, filters });
}

export const AUDIO_EXTENSIONS = ['mp3', 'wav', 'ogg', 'oga', 'flac', 'm4a', 'aac', 'mp4'];

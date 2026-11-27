// TypeScript mirrors of the Rust data model (serde camelCase / snake_case enums).

export type Language = 'ar' | 'en';
export type NoiseMode = 'off' | 'low' | 'medium' | 'strong';
export type PerformanceProfile = 'low_latency' | 'balanced' | 'max_stability';
export type InputChannel = 'mix' | 'left' | 'right';
export type SpectralMode = 'normal' | 'robot' | 'whisper';
export type DistortionKind = 'soft' | 'hard' | 'fuzz';
export type BandMode = 'radio' | 'telephone' | 'walkie_talkie' | 'megaphone';
export type EngineState = 'stopped' | 'running' | 'recovering' | 'error';
export type VirtualKind = 'vb_cable' | 'voice_meeter' | 'other';

export interface DeviceRef {
  id: string;
  name: string;
}

export interface DeviceInfo {
  id: string;
  name: string;
  isDefault: boolean;
  virtualKind: VirtualKind | null;
  deviceType: string;
  defaultSampleRate: number | null;
  channels: number | null;
  sampleFormat: string | null;
  supports48k: boolean;
}

export interface VirtualCableStatus {
  installed: boolean;
  playbackDevice: DeviceInfo | null;
  recordingDevice: DeviceInfo | null;
}

export interface DeviceList {
  host: string;
  inputs: DeviceInfo[];
  outputs: DeviceInfo[];
  virtualCable: VirtualCableStatus;
}

export interface NoiseParams {
  mode: NoiseMode;
  custom: boolean;
  strength: number;
  vadGate: boolean;
  vadThreshold: number;
  vadGateRangeDb: number;
  stationary: boolean;
  stationaryFloorDb: number;
}

export interface MicSettings {
  noise: NoiseParams;
  hpf: { enabled: boolean; freqHz: number };
  gate: {
    enabled: boolean;
    thresholdDb: number;
    attackMs: number;
    holdMs: number;
    releaseMs: number;
    rangeDb: number;
  };
  expander: { enabled: boolean; thresholdDb: number; ratio: number; rangeDb: number };
  agc: { enabled: boolean; targetDb: number; maxGainDb: number };
  eq: { enabled: boolean; bands: number[] };
  deesser: { enabled: boolean; freqHz: number; thresholdDb: number; maxReductionDb: number };
  compressor: {
    enabled: boolean;
    thresholdDb: number;
    ratio: number;
    kneeDb: number;
    attackMs: number;
    releaseMs: number;
    makeupDb: number;
  };
  limiter: { enabled: boolean; ceilingDb: number };
}

export interface ShelfParams {
  enabled: boolean;
  gainDb: number;
  freqHz: number;
}

export interface VoiceSettings {
  pitch: { enabled: boolean; semitones: number; formant: number; mode: SpectralMode; robotPitchHz: number };
  robot: { enabled: boolean; freqHz: number; depth: number };
  distortion: { enabled: boolean; kind: DistortionKind; driveDb: number; toneHz: number; mix: number };
  bitcrush: { enabled: boolean; bits: number; downsample: number; mix: number };
  band: { enabled: boolean; mode: BandMode; mix: number };
  eq: { enabled: boolean; bands: number[] };
  bass: ShelfParams;
  treble: ShelfParams;
  clarity: number;
  chorus: { enabled: boolean; rateHz: number; depthMs: number; mix: number };
  flanger: { enabled: boolean; rateHz: number; depthMs: number; feedback: number; mix: number };
  phaser: { enabled: boolean; rateHz: number; depth: number; feedback: number; mix: number };
  echo: { enabled: boolean; timeMs: number; feedback: number; dampingHz: number; mix: number };
  delay: { enabled: boolean; timeMs: number; feedback: number; mix: number; pingPong: boolean };
  reverb: { enabled: boolean; size: number; damping: number; width: number; mix: number; predelayMs: number };
  stereo: { enabled: boolean; width: number; haasMs: number };
  intensity: number;
  outputGainDb: number;
}

export interface VoiceState {
  activePreset: string;
  enabled: boolean;
  settings: VoiceSettings;
}

export interface AudioPrefs {
  input: DeviceRef | null;
  virtualOutput: DeviceRef | null;
  monitorOutput: DeviceRef | null;
  monitorEnabled: boolean;
  hearSoundboard: boolean;
  inputGainDb: number;
  micVolume: number;
  outputVolume: number;
  monitorVolume: number;
  soundboardVolume: number;
  profile: PerformanceProfile;
  inputChannel: InputChannel;
  feedbackProtection: boolean;
  autoStart: boolean;
  closeToTray: boolean;
}

export interface HotkeySettings {
  pushToTalkEnabled: boolean;
  pushToTalk: string | null;
  toggleMute: string | null;
  toggleNoise: string | null;
  toggleVoice: string | null;
  nextPreset: string | null;
  prevPreset: string | null;
  stopSounds: string | null;
  presets: Record<string, string>;
}

export interface AppSettings {
  version: number;
  language: Language;
  audio: AudioPrefs;
  mic: MicSettings;
  voice: VoiceState;
  hotkeys: HotkeySettings;
  muted: boolean;
  wizardCompleted: boolean;
  activeProfile: string | null;
  lastNoiseMode: NoiseMode;
}

export interface BuiltinPreset {
  id: string;
  category: string;
  icon: string;
  voice: VoiceSettings;
}

export interface UserPreset {
  id: string;
  name: string;
  icon: string;
  basedOn: string | null;
  voice: VoiceSettings;
  createdAt: number;
}

export interface SoundEntry {
  id: string;
  name: string;
  file: string;
  category: string | null;
  volume: number;
  hotkey: string | null;
  color: string;
  duration: number;
}

export interface Category {
  id: string;
  name: string;
}

export interface SoundboardProfile {
  id: string;
  name: string;
  categories: Category[];
  sounds: SoundEntry[];
  createdAt: number;
}

export interface SoundboardData {
  categories: Category[];
  sounds: SoundEntry[];
  profiles: SoundboardProfile[];
}

export interface GameProfile {
  id: string;
  name: string;
  icon: string;
  mic: MicSettings;
  voice: VoiceState;
  micVolume: number;
  soundboardVolume: number;
  pushToTalkEnabled: boolean;
  soundboardProfile: string | null;
  createdAt: number;
}

export interface StreamInfo {
  deviceName: string;
  deviceId: string;
  sampleRate: number;
  channels: number;
  sampleFormat: string;
  bufferFrames: number | null;
}

export interface RoutingIssue {
  severity: 'error' | 'warning' | 'info';
  code: string;
  detail: string;
}

export interface EngineStatus {
  state: EngineState;
  message: string | null;
  errorCode: string | null;
  input: StreamInfo | null;
  virtualOutput: StreamInfo | null;
  monitor: StreamInfo | null;
  profile: PerformanceProfile;
  issues: RoutingIssue[];
}

export interface AppInfo {
  version: string;
  configDir: string;
  dataDir: string;
  os: string;
}

export interface Bootstrap {
  settings: AppSettings;
  builtinPresets: BuiltinPreset[];
  userPresets: UserPreset[];
  soundboard: SoundboardData;
  profiles: GameProfile[];
  builtinProfiles: GameProfile[];
  devices: DeviceList;
  status: EngineStatus;
  app: AppInfo;
}

export interface MeterFrame {
  running: boolean;
  inputPeak: number;
  inputRms: number;
  outputPeak: number;
  outputRms: number;
  vad: number;
  voiceActive: boolean;
  compressorGrDb: number;
  limiterGrDb: number;
  agcGainDb: number;
  dspLoad: number;
  latencyMs: number;
  micOpen: boolean;
  pttPressed: boolean;
  recording: number;
  waveform: number[];
  spectrum: number[];
  playing: { id: string; progress: number }[];
}

export interface ApiError {
  code: string;
  message: string;
}

export interface ImportResult {
  imported: SoundEntry[];
  errors: ApiError[];
}

export interface HotkeyError {
  accelerator: string;
  action: string;
  message: string;
}

export interface StatsSnapshot {
  dspLoad: number;
  dspLoadPeak: number;
  dspLatencyMs: number;
  totalLatencyMs: number;
  inputCallbacks: number;
  virtualUnderruns: number;
  monitorUnderruns: number;
  virtualOverruns: number;
  monitorOverruns: number;
  virtualFillMs: number;
  monitorFillMs: number;
  virtualTargetMs: number;
  monitorTargetMs: number;
  virtualDriftPpm: number;
  monitorDriftPpm: number;
  streamErrors: number;
  feedbackTrips: number;
}

export interface Diagnostics {
  app: AppInfo;
  devices: DeviceList;
  status: EngineStatus;
  stats: StatsSnapshot;
  issues: RoutingIssue[];
  hotkeyErrors: string[];
  soundCount: number;
  presetCount: number;
  profileCount: number;
}

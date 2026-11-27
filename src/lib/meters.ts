// Meter frames arrive ~30×/s. They are kept outside React state; canvases read them directly in
// requestAnimationFrame and numeric widgets re-render at a reduced rate.

import { useEffect, useState } from 'react';
import type { MeterFrame } from './types';

export const EMPTY_FRAME: MeterFrame = {
  running: false,
  inputPeak: 0,
  inputRms: 0,
  outputPeak: 0,
  outputRms: 0,
  vad: 0,
  voiceActive: false,
  compressorGrDb: 0,
  limiterGrDb: 0,
  agcGainDb: 0,
  dspLoad: 0,
  latencyMs: 0,
  micOpen: true,
  pttPressed: false,
  recording: 0,
  waveform: [],
  spectrum: [],
  playing: [],
};

let latest: MeterFrame = EMPTY_FRAME;
const subscribers = new Set<(f: MeterFrame) => void>();

export function pushFrame(f: MeterFrame) {
  latest = f;
  subscribers.forEach((cb) => cb(f));
}

export function latestFrame(): MeterFrame {
  return latest;
}

export function subscribeMeters(cb: (f: MeterFrame) => void): () => void {
  subscribers.add(cb);
  return () => subscribers.delete(cb);
}

/** Re-render with the latest frame at most `fps` times per second. */
export function useMeterFrame(fps = 10): MeterFrame {
  const [frame, setFrame] = useState<MeterFrame>(latest);
  useEffect(() => {
    let last = 0;
    return subscribeMeters((f) => {
      const now = performance.now();
      if (now - last >= 1000 / fps) {
        last = now;
        setFrame(f);
      }
    });
  }, [fps]);
  return frame;
}

/** Linear amplitude → 0..1 meter position on a −60..0 dB scale. */
export function meterPosition(amplitude: number): number {
  if (amplitude <= 0.001) return 0;
  const db = 20 * Math.log10(amplitude);
  return Math.min(1, Math.max(0, (db + 60) / 60));
}

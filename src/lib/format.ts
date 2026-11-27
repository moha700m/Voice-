export function fmtDb(v: number, digits = 1): string {
  if (!Number.isFinite(v) || v <= -120) return '−∞ dB';
  const s = v.toFixed(digits);
  return `${v > 0 ? '+' : ''}${s.replace('-', '−')} dB`;
}

export function fmtSigned(v: number, digits = 1, unit = ''): string {
  const s = Math.abs(v).toFixed(digits);
  const sign = v > 0.0001 ? '+' : v < -0.0001 ? '−' : '';
  return `${sign}${s}${unit ? ` ${unit}` : ''}`;
}

export function fmtPct(v: number): string {
  return `${Math.round(v * 100)}%`;
}

export function fmtMs(v: number): string {
  return `${Math.round(v)} ms`;
}

export function fmtHz(v: number): string {
  return v >= 1000 ? `${(v / 1000).toFixed(v >= 10000 ? 0 : 1)} kHz` : `${Math.round(v)} Hz`;
}

export function fmtSeconds(v: number): string {
  if (v < 60) return `${v.toFixed(1)}s`;
  const m = Math.floor(v / 60);
  const s = Math.round(v % 60);
  return `${m}:${String(s).padStart(2, '0')}`;
}

export function linToDb(v: number): number {
  return v <= 1e-6 ? -120 : 20 * Math.log10(v);
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v));
}

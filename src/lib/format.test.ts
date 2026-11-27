import { describe, expect, it } from 'vitest';
import { clamp, fmtDb, fmtHz, fmtSeconds, fmtSigned, linToDb } from './format';
import { meterPosition } from './meters';

describe('formatting', () => {
  it('formats decibels and frequencies', () => {
    expect(fmtDb(3)).toBe('+3.0 dB');
    expect(fmtDb(-6.5)).toBe('−6.5 dB');
    expect(fmtDb(-200)).toBe('−∞ dB');
    expect(fmtHz(440)).toBe('440 Hz');
    expect(fmtHz(3500)).toBe('3.5 kHz');
    expect(fmtHz(12000)).toBe('12 kHz');
  });

  it('formats signed values and durations', () => {
    expect(fmtSigned(-4, 1, 'st')).toBe('−4.0 st');
    expect(fmtSigned(0, 0)).toBe('0');
    expect(fmtSeconds(2.04)).toBe('2.0s');
    expect(fmtSeconds(75)).toBe('1:15');
  });

  it('maps amplitude to a −60..0 dB meter scale', () => {
    expect(meterPosition(0)).toBe(0);
    expect(meterPosition(1)).toBe(1);
    expect(meterPosition(0.001)).toBe(0);
    expect(meterPosition(10 ** (-30 / 20))).toBeCloseTo(0.5, 5);
    expect(linToDb(0.5)).toBeCloseTo(-6.02, 2);
    expect(clamp(5, 0, 1)).toBe(1);
  });
});

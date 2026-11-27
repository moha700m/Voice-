import { describe, expect, it } from 'vitest';
import { dictionaries, hasKey, translate } from './i18n';
import fixture from './fixtures/bootstrap.json';

describe('i18n', () => {
  it('Arabic and English define exactly the same keys with non-empty text', () => {
    const en = Object.keys(dictionaries.en).sort();
    const ar = Object.keys(dictionaries.ar).sort();
    expect(ar).toEqual(en);
    for (const k of en) {
      expect(dictionaries.en[k as keyof typeof dictionaries.en].trim()).not.toBe('');
      expect(dictionaries.ar[k as keyof typeof dictionaries.ar].trim()).not.toBe('');
    }
  });

  it('keeps placeholders consistent between languages', () => {
    const vars = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort().join(',');
    for (const k of Object.keys(dictionaries.en) as (keyof typeof dictionaries.en)[]) {
      expect(vars(dictionaries.ar[k]), k).toBe(vars(dictionaries.en[k]));
    }
  });

  it('interpolates variables', () => {
    expect(translate('en', 'sb.imported', { count: 3 })).toBe('3 sound(s) imported');
    expect(translate('ar', 'wiz.step', { n: 2, total: 6 })).toBe('الخطوة 2 من 6');
  });

  it('has a name and description for every built-in preset and profile', () => {
    for (const p of fixture.builtinPresets) {
      expect(hasKey(`preset.${p.id}`), p.id).toBe(true);
      expect(hasKey(`presetDesc.${p.id}`), p.id).toBe(true);
    }
    for (const p of fixture.builtinProfiles) {
      expect(hasKey(`profile.${p.id}`), p.id).toBe(true);
    }
    expect(fixture.builtinPresets).toHaveLength(20);
  });

  it('translates every engine error and routing issue code the backend can emit', () => {
    const errors = ['no_input_device', 'device_not_found', 'routing', 'stream', 'not_running', 'device_lost'];
    const issues = [
      'loop_input_is_virtual_output',
      'monitor_equals_virtual_output',
      'input_is_virtual',
      'no_virtual_output',
      'virtual_output_not_a_cable',
      'monitor_on_speakers',
      'device_missing',
      'vb_cable_missing',
      'no_inputs',
    ];
    errors.forEach((c) => expect(hasKey(`err.${c}`), c).toBe(true));
    issues.forEach((c) => expect(hasKey(`issue.${c}`), c).toBe(true));
  });
});

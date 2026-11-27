import { describe, expect, it } from 'vitest';
import { acceleratorFromEvent, findDuplicates, prettyAccelerator } from './hotkey';

const ev = (
  code: string,
  mods: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }> = {},
) => ({
  code,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  metaKey: false,
  ...mods,
});

describe('hotkeys', () => {
  it('builds accelerators the Rust parser understands', () => {
    expect(acceleratorFromEvent(ev('KeyM', { ctrlKey: true, shiftKey: true }))).toBe('Control+Shift+KeyM');
    expect(acceleratorFromEvent(ev('F13'))).toBe('F13');
    expect(acceleratorFromEvent(ev('Digit1', { altKey: true }))).toBe('Alt+Digit1');
    expect(acceleratorFromEvent(ev('Backquote'))).toBe('Backquote');
  });

  it('ignores modifier-only and unsupported keys', () => {
    expect(acceleratorFromEvent(ev('ShiftLeft', { shiftKey: true }))).toBeNull();
    expect(acceleratorFromEvent(ev('ControlRight', { ctrlKey: true }))).toBeNull();
    expect(acceleratorFromEvent(ev('IntlBackslash'))).toBeNull();
  });

  it('formats accelerators for display', () => {
    expect(prettyAccelerator('Control+Shift+KeyM')).toBe('Ctrl + Shift + M');
    expect(prettyAccelerator('Super+Digit5')).toBe('Win + 5');
    expect(prettyAccelerator('Numpad7')).toBe('Num 7');
    expect(prettyAccelerator(null)).toBe('');
  });

  it('detects duplicate bindings', () => {
    const d = findDuplicates(['F1', 'F2', null, 'F1', undefined, 'Control+KeyA', 'Control+KeyA']);
    expect([...d].sort()).toEqual(['Control+KeyA', 'F1']);
  });
});

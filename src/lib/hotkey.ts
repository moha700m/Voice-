// Accelerator strings use KeyboardEvent.code names joined by "+", e.g. "Control+Shift+KeyM".
// This matches what the Rust global-shortcut parser accepts.

const MODIFIER_CODES = new Set([
  'ControlLeft',
  'ControlRight',
  'ShiftLeft',
  'ShiftRight',
  'AltLeft',
  'AltRight',
  'MetaLeft',
  'MetaRight',
  'OSLeft',
  'OSRight',
]);

// Keys the global-shortcut backend understands.
const SUPPORTED =
  /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Numpad[0-9]|Numpad(Add|Subtract|Multiply|Divide|Decimal|Enter)|Arrow(Up|Down|Left|Right)|Backquote|Backslash|BracketLeft|BracketRight|Comma|Equal|Minus|Period|Quote|Semicolon|Slash|Space|Tab|Enter|Backspace|Delete|Insert|Home|End|PageUp|PageDown|CapsLock|ScrollLock|Pause|PrintScreen|NumLock|Escape)$/;

export interface KeyLike {
  code: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

/** Build an accelerator from a keydown event, or null if it is only a modifier / unsupported. */
export function acceleratorFromEvent(e: KeyLike): string | null {
  if (MODIFIER_CODES.has(e.code) || !SUPPORTED.test(e.code)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Control');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  if (e.metaKey) parts.push('Super');
  parts.push(e.code);
  return parts.join('+');
}

const PRETTY: Record<string, string> = {
  Control: 'Ctrl',
  Super: 'Win',
  Backquote: '`',
  Backslash: '\\',
  BracketLeft: '[',
  BracketRight: ']',
  Comma: ',',
  Equal: '=',
  Minus: '-',
  Period: '.',
  Quote: "'",
  Semicolon: ';',
  Slash: '/',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  PageUp: 'PgUp',
  PageDown: 'PgDn',
  CapsLock: 'Caps Lock',
  NumpadAdd: 'Num +',
  NumpadSubtract: 'Num -',
  NumpadMultiply: 'Num *',
  NumpadDivide: 'Num /',
  NumpadDecimal: 'Num .',
  NumpadEnter: 'Num Enter',
};

export function prettyAccelerator(acc: string | null | undefined): string {
  if (!acc) return '';
  return acc
    .split('+')
    .map((p) => {
      if (PRETTY[p]) return PRETTY[p];
      if (p.startsWith('Key')) return p.slice(3);
      if (p.startsWith('Digit')) return p.slice(5);
      if (p.startsWith('Numpad')) return `Num ${p.slice(6)}`;
      return p;
    })
    .join(' + ');
}

/** Find accelerators used more than once across all bindings. */
export function findDuplicates(bindings: (string | null | undefined)[]): Set<string> {
  const seen = new Set<string>();
  const dup = new Set<string>();
  for (const b of bindings) {
    if (!b) continue;
    if (seen.has(b)) dup.add(b);
    seen.add(b);
  }
  return dup;
}

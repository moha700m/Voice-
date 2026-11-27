import { useStore, useT } from './store';
import type { I18nKey } from './i18n';
import type { VoiceSettings } from './types';

export interface PresetInfo {
  id: string;
  name: string;
  desc: string;
  icon: string;
  category: string;
  voice: VoiceSettings | null;
}

/** Resolve display info for `builtin:<id>` / `user:<id>` preset references. */
export function usePresetInfo() {
  const t = useT();
  const builtins = useStore((s) => s.builtinPresets);
  const users = useStore((s) => s.userPresets);
  return (ref: string): PresetInfo => {
    if (ref.startsWith('builtin:')) {
      const id = ref.slice(8);
      const p = builtins.find((b) => b.id === id);
      return {
        id: ref,
        name: t(`preset.${id}` as I18nKey),
        desc: t(`presetDesc.${id}` as I18nKey),
        icon: p?.icon ?? 'sparkles',
        category: p?.category ?? 'natural',
        voice: p?.voice ?? null,
      };
    }
    const u = users.find((x) => `user:${x.id}` === ref);
    const base = u?.basedOn?.startsWith('builtin:') ? t(`preset.${u.basedOn.slice(8)}` as I18nKey) : null;
    return {
      id: ref,
      name: u?.name ?? ref,
      desc: base ? t('presets.basedOn', { name: base }) : '',
      icon: u?.icon ?? 'sparkles',
      category: 'mine',
      voice: u?.voice ?? null,
    };
  };
}

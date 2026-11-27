import { useMemo, useState } from 'react';
import { RotateCcw, Save, SlidersHorizontal, Sparkles } from 'lucide-react';
import { api } from '../lib/api';
import { useStore, useT } from '../lib/store';
import { fmtDb, fmtPct, fmtSigned } from '../lib/format';
import type { VoiceSettings } from '../lib/types';
import { PresetIcon } from '../components/audio';
import { CATEGORY_TONES } from '../lib/presetMeta';
import EffectsLibrary from '../components/EffectsLibrary';
import { usePresetInfo } from '../lib/presetInfo';
import { Badge, Button, Card, PageHeader, PromptDialog, Slider, Switch } from '../components/ui';
import { cx } from '../lib/cx';
import type { I18nKey } from '../lib/i18n';

const CATEGORIES = ['all', 'natural', 'character', 'creature', 'machine', 'device', 'fun', 'mine'] as const;

function QuickControls() {
  const t = useT();
  const v = useStore((s) => s.settings!.voice.settings);
  const patch = useStore((s) => s.patchVoiceSettings);
  const set = (fn: (x: VoiceSettings) => void) =>
    patch((x) => {
      fn(x);
      return x;
    });
  const st = t('ctl.semitones');
  return (
    <div className="grid grid-cols-1 gap-x-8 gap-y-5 md:grid-cols-2">
      <Slider
        label={t('ctl.pitch')}
        value={v.pitch.semitones}
        min={-12}
        max={12}
        step={0.5}
        center={0}
        format={(n) => fmtSigned(n, 1, st)}
        onChange={(n) =>
          set((x) => {
            x.pitch.semitones = n;
            x.pitch.enabled = n !== 0 || x.pitch.formant !== 0 || x.pitch.mode !== 'normal';
          })
        }
        disabled={v.pitch.mode !== 'normal'}
      />
      <Slider
        label={t('ctl.formant')}
        value={v.pitch.formant}
        min={-12}
        max={12}
        step={0.5}
        center={0}
        format={(n) => fmtSigned(n, 1, st)}
        onChange={(n) =>
          set((x) => {
            x.pitch.formant = n;
            x.pitch.enabled = n !== 0 || x.pitch.semitones !== 0 || x.pitch.mode !== 'normal';
          })
        }
      />
      <Slider
        label={t('ctl.bass')}
        value={v.bass.enabled ? v.bass.gainDb : 0}
        min={-12}
        max={15}
        step={0.5}
        center={0}
        format={(n) => fmtDb(n)}
        onChange={(n) => set((x) => ((x.bass.gainDb = n), (x.bass.enabled = n !== 0)))}
      />
      <Slider
        label={t('ctl.treble')}
        value={v.treble.enabled ? v.treble.gainDb : 0}
        min={-12}
        max={15}
        step={0.5}
        center={0}
        format={(n) => fmtDb(n)}
        onChange={(n) => set((x) => ((x.treble.gainDb = n), (x.treble.enabled = n !== 0)))}
      />
      <Slider
        label={t('ctl.reverb')}
        value={v.reverb.enabled ? v.reverb.mix : 0}
        min={0}
        max={1}
        format={fmtPct}
        onChange={(n) => set((x) => ((x.reverb.mix = n), (x.reverb.enabled = n > 0)))}
      />
      <Slider
        label={t('ctl.echo')}
        value={v.echo.enabled ? v.echo.mix : 0}
        min={0}
        max={1}
        format={fmtPct}
        onChange={(n) => set((x) => ((x.echo.mix = n), (x.echo.enabled = n > 0)))}
      />
      <Slider
        label={t('ctl.distortion')}
        value={v.distortion.enabled ? v.distortion.mix : 0}
        min={0}
        max={1}
        format={fmtPct}
        onChange={(n) => set((x) => ((x.distortion.mix = n), (x.distortion.enabled = n > 0)))}
      />
      <Slider
        label={t('ctl.clarity')}
        value={v.clarity}
        min={0}
        max={1}
        format={fmtPct}
        onChange={(n) => set((x) => (x.clarity = n))}
      />
      <Slider
        label={t('ctl.intensity')}
        value={v.intensity}
        min={0}
        max={1}
        center={1}
        format={fmtPct}
        onChange={(n) => set((x) => (x.intensity = n))}
      />
      <Slider
        label={t('ctl.outputGain')}
        value={v.outputGainDb}
        min={-12}
        max={12}
        step={0.5}
        center={0}
        format={(n) => fmtDb(n)}
        onChange={(n) => set((x) => (x.outputGainDb = n))}
      />
    </div>
  );
}

export default function Voices() {
  const t = useT();
  const builtins = useStore((s) => s.builtinPresets);
  const users = useStore((s) => s.userPresets);
  const voice = useStore((s) => s.settings!.voice);
  const applyPreset = useStore((s) => s.applyPreset);
  const setVoiceEnabled = useStore((s) => s.setVoiceEnabled);
  const reportError = useStore((s) => s.reportError);
  const toast = useStore((s) => s.toast);
  const info = usePresetInfo();
  const [cat, setCat] = useState<(typeof CATEGORIES)[number]>('all');
  const [saving, setSaving] = useState(false);

  const refs = useMemo(
    () => [...builtins.map((b) => `builtin:${b.id}`), ...users.map((u) => `user:${u.id}`)],
    [builtins, users],
  );
  const shown = refs.filter((r) => cat === 'all' || info(r).category === cat);
  const active = info(voice.activePreset);
  const modified = !!active.voice && JSON.stringify(active.voice) !== JSON.stringify(voice.settings);

  const saveAs = async (name: string) => {
    try {
      const p = await api.saveUserPreset(name, active.icon, voice.activePreset, voice.settings);
      const s = useStore.getState();
      useStore.setState({
        userPresets: [...s.userPresets, p],
        settings: { ...s.settings!, voice: { ...s.settings!.voice, activePreset: `user:${p.id}` } },
      });
      toast('success', t('toast.presetSaved'));
    } catch (e) {
      reportError(e);
    }
  };
  const updateCurrent = async () => {
    const u = users.find((x) => `user:${x.id}` === voice.activePreset);
    if (!u) return;
    try {
      const p = await api.updateUserPreset({ ...u, voice: voice.settings });
      useStore.setState({ userPresets: users.map((x) => (x.id === p.id ? p : x)) });
      toast('success', t('toast.presetSaved'));
    } catch (e) {
      reportError(e);
    }
  };

  return (
    <div className="mx-auto max-w-[1400px]">
      <PageHeader
        title={t('voices.title')}
        subtitle={t('voices.subtitle')}
        actions={
          <div className="flex items-center gap-3 rounded-2xl border border-white/[0.07] bg-white/[0.03] px-4 py-2">
            <span className="text-sm text-ink-200">{t('studio.voiceChanger')}</span>
            <Switch checked={voice.enabled} onChange={setVoiceEnabled} />
          </div>
        }
      />
      <div className="mb-5 flex flex-wrap gap-2">
        {CATEGORIES.map((c) => (
          <button
            key={c}
            type="button"
            onClick={() => setCat(c)}
            className={cx(
              'rounded-full border px-4 py-1.5 text-xs font-medium transition-colors',
              cat === c
                ? 'border-brand-400/50 bg-brand-500/20 text-white'
                : 'border-white/[0.08] text-ink-300 hover:text-white',
            )}
          >
            {t(`voices.cat.${c}` as I18nKey)}
          </button>
        ))}
      </div>
      {!voice.enabled && (
        <div className="mb-4 rounded-2xl border border-amber-400/20 bg-amber-500/10 px-4 py-3 text-sm text-amber-100">
          {t('voices.disabledHint')}
        </div>
      )}
      <div className="grid grid-cols-2 gap-3 md:grid-cols-3 lg:grid-cols-4 2xl:grid-cols-5">
        {shown.map((ref) => {
          const p = info(ref);
          const isActive = voice.activePreset === ref;
          return (
            <button
              key={ref}
              type="button"
              onClick={() => applyPreset(ref)}
              className={cx(
                'group relative flex items-center gap-3 overflow-hidden rounded-2xl border p-3.5 text-start transition-all duration-200',
                isActive
                  ? 'border-brand-400/60 bg-brand-500/[0.12] shadow-glow'
                  : 'border-white/[0.07] bg-white/[0.025] hover:-translate-y-0.5 hover:border-white/15 hover:bg-white/[0.05]',
              )}
            >
              <div
                className={cx(
                  'flex size-12 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br ring-1 ring-white/10 transition-transform group-hover:scale-105',
                  CATEGORY_TONES[p.category] ?? CATEGORY_TONES.natural,
                )}
              >
                <PresetIcon name={p.icon} className="size-6 text-white" />
              </div>
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm font-semibold text-white">
                  <bdi>{p.name}</bdi>
                </div>
                <div className="truncate text-[11px] text-ink-300">{p.desc}</div>
              </div>
              {isActive && <span className="brand-gradient absolute end-3 top-3 size-2 rounded-full" />}
            </button>
          );
        })}
      </div>

      <div className="mt-6 grid grid-cols-1 gap-5 xl:grid-cols-12">
        <div className="xl:col-span-5">
          <Card
            title={t('voices.adjust')}
            subtitle={
              <span className="flex items-center gap-2">
                <bdi>{active.name}</bdi>
                {modified && <Badge tone="warning">{t('voices.modified')}</Badge>}
              </span>
            }
            icon={<SlidersHorizontal className="size-4" />}
          >
            <QuickControls />
            <div className="mt-6 flex flex-wrap gap-2">
              <Button variant="primary" icon={<Save className="size-4" />} onClick={() => setSaving(true)}>
                {t('voices.saveAs')}
              </Button>
              {voice.activePreset.startsWith('user:') && modified && (
                <Button variant="subtle" onClick={updateCurrent}>
                  {t('common.save')}
                </Button>
              )}
              <Button
                variant="ghost"
                icon={<RotateCcw className="size-4" />}
                disabled={!modified}
                onClick={() => applyPreset(voice.activePreset)}
              >
                {t('voices.resetPreset')}
              </Button>
            </div>
          </Card>
        </div>
        <div className="xl:col-span-7">
          <Card
            title={t('voices.library')}
            subtitle={t('voices.libraryHint')}
            icon={<Sparkles className="size-4" />}
          >
            <EffectsLibrary />
          </Card>
        </div>
      </div>
      <PromptDialog
        open={saving}
        title={t('voices.saveAs')}
        label={t('presets.presetName')}
        initial={active.category === 'mine' ? active.name : `${active.name} +`}
        confirm={t('common.save')}
        cancel={t('common.cancel')}
        onSubmit={saveAs}
        onClose={() => setSaving(false)}
      />
    </div>
  );
}

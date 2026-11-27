import {
  Cable,
  Headphones,
  Mic,
  MicOff,
  Radio,
  Sparkles,
  Volume2,
  WandSparkles as Wand2,
} from 'lucide-react';
import { useStore, useT } from '../lib/store';
import { useMeterFrame } from '../lib/meters';
import { fmtDb, fmtPct } from '../lib/format';
import type { NoiseMode } from '../lib/types';
import { LevelMeter, PowerButton, PresetIcon, Visualizer } from '../components/audio';
import { CATEGORY_TONES } from '../lib/presetMeta';
import { Badge, Button, Card, Dot, PageHeader, Segmented, Slider, Switch } from '../components/ui';
import { cx } from '../lib/cx';
import AdvancedMic from '../components/AdvancedMic';
import MicTest from '../components/MicTest';
import { usePresetInfo } from '../lib/presetInfo';

function Hero() {
  const t = useT();
  const status = useStore((s) => s.status);
  const busy = useStore((s) => s.engineBusy);
  const toggleEngine = useStore((s) => s.toggleEngine);
  const settings = useStore((s) => s.settings!);
  const devices = useStore((s) => s.devices);
  const f = useMeterFrame(8);
  const running = status.state === 'running';
  const title =
    status.state === 'running'
      ? t('engine.running')
      : status.state === 'recovering'
        ? t('engine.recovering')
        : status.state === 'error'
          ? t('engine.error')
          : t('engine.stopped');
  const micName =
    status.input?.deviceName ??
    settings.audio.input?.name ??
    devices?.inputs.find((d) => d.isDefault)?.name ??
    t('common.default');
  const vmName = status.virtualOutput?.deviceName ?? settings.audio.virtualOutput?.name;
  const ptt = settings.hotkeys.pushToTalkEnabled;

  return (
    <section className="surface relative overflow-hidden">
      <div className="pointer-events-none absolute -top-24 end-0 h-64 w-[50%] rounded-full bg-brand-600/15 blur-3xl" />
      <div className="relative flex flex-col gap-6 p-6 lg:flex-row lg:items-center">
        <PowerButton
          state={status.state}
          busy={busy}
          onClick={toggleEngine}
          label={running || status.state === 'recovering' ? t('engine.stop') : t('engine.start')}
        />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2.5">
            <Dot
              tone={
                running
                  ? 'success'
                  : status.state === 'recovering'
                    ? 'warning'
                    : status.state === 'error'
                      ? 'danger'
                      : 'neutral'
              }
            />
            <h2 className="text-xl font-bold text-white">{title}</h2>
          </div>
          <p className="mt-1.5 max-w-xl text-sm leading-relaxed text-ink-300">
            {status.state === 'error' && status.message
              ? status.message
              : running
                ? t('engine.startHint')
                : t('engine.stoppedHint')}
          </p>
          <div className="mt-4 flex flex-wrap gap-2">
            <Badge tone="neutral">
              <Mic className="size-3.5" />
              <bdi className="max-w-56 truncate">{micName}</bdi>
            </Badge>
            <Badge tone={vmName ? 'info' : 'warning'}>
              <Cable className="size-3.5" />
              {vmName ? <bdi className="max-w-56 truncate">{vmName}</bdi> : t('studio.vmNotSelected')}
            </Badge>
            {settings.muted ? (
              <Badge tone="danger">
                <MicOff className="size-3.5" />
                {t('studio.muted')}
              </Badge>
            ) : ptt ? (
              <Badge tone={f.pttPressed ? 'success' : 'warning'}>
                <Radio className="size-3.5" />
                {f.pttPressed ? t('studio.pttHeld') : t('studio.pttIdle')}
              </Badge>
            ) : null}
            {running && (
              <Badge tone={f.voiceActive ? 'success' : 'neutral'}>
                <span
                  className={cx('size-1.5 rounded-full', f.voiceActive ? 'bg-emerald-300' : 'bg-ink-400')}
                />
                {f.voiceActive ? t('studio.voiceDetected') : t('studio.listening')}
              </Badge>
            )}
          </div>
        </div>
        <div className="h-36 w-full rounded-2xl border border-white/[0.06] bg-ink-950/50 p-3 lg:w-[38%]">
          <Visualizer />
        </div>
      </div>
    </section>
  );
}

function NoiseCard() {
  const t = useT();
  const noise = useStore((s) => s.settings!.mic.noise);
  const setNoiseMode = useStore((s) => s.setNoiseMode);
  const f = useMeterFrame(8);
  const modes: NoiseMode[] = ['off', 'low', 'medium', 'strong'];
  const desc = {
    off: 'noise.offDesc',
    low: 'noise.lowDesc',
    medium: 'noise.mediumDesc',
    strong: 'noise.strongDesc',
  } as const;
  return (
    <Card
      title={t('studio.noTitle')}
      icon={<Sparkles className="size-4" />}
      actions={
        noise.custom && noise.mode !== 'off' ? (
          <Badge tone="brand">{t('noise.customActive')}</Badge>
        ) : undefined
      }
    >
      <Segmented
        size="lg"
        value={noise.mode}
        onChange={setNoiseMode}
        options={modes.map((m) => ({ value: m, label: t(`noise.${m}`) }))}
      />
      <p className="mt-4 min-h-10 text-sm leading-relaxed text-ink-300">{t(desc[noise.mode])}</p>
      <div className="mt-3 flex items-center gap-3">
        <span className="text-xs text-ink-400">VAD</span>
        <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-white/[0.06]">
          <div
            className="h-full origin-[left] rounded-full bg-emerald-400/80 transition-transform duration-150 rtl:origin-[right]"
            style={{ transform: `scaleX(${noise.mode === 'off' ? 0 : f.vad})` }}
          />
        </div>
        <bdi dir="ltr" className="w-10 text-end font-mono text-[11px] text-ink-300">
          {fmtPct(noise.mode === 'off' ? 0 : f.vad)}
        </bdi>
      </div>
    </Card>
  );
}

function VoiceCard() {
  const t = useT();
  const voice = useStore((s) => s.settings!.voice);
  const setVoiceEnabled = useStore((s) => s.setVoiceEnabled);
  const applyPreset = useStore((s) => s.applyPreset);
  const setPage = useStore((s) => s.setPage);
  const info = usePresetInfo();
  const current = info(voice.activePreset);
  const quick = [
    'builtin:natural',
    'builtin:deep',
    'builtin:female',
    'builtin:robot',
    'builtin:demon',
    'builtin:radio',
  ];
  return (
    <Card
      title={t('studio.voice')}
      icon={<Wand2 className="size-4" />}
      actions={<Switch checked={voice.enabled} onChange={setVoiceEnabled} />}
    >
      <div className="flex items-center gap-4">
        <div
          className={cx(
            'flex size-16 shrink-0 items-center justify-center rounded-2xl bg-gradient-to-br ring-1 ring-white/10',
            CATEGORY_TONES[current.category] ?? CATEGORY_TONES.natural,
          )}
        >
          <PresetIcon name={current.icon} className="size-7 text-white" />
        </div>
        <div className="min-w-0 flex-1">
          <div className="truncate text-lg font-semibold text-white">
            <bdi>{current.name}</bdi>
          </div>
          <div className="truncate text-xs text-ink-300">
            {voice.enabled ? current.desc : t('voices.disabledHint')}
          </div>
        </div>
        <Button variant="subtle" size="sm" onClick={() => setPage('voices')}>
          {t('studio.changeVoice')}
        </Button>
      </div>
      <div className="mt-4 flex flex-wrap gap-2">
        {quick.map((id) => {
          const p = info(id);
          const active = voice.activePreset === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => applyPreset(id)}
              className={cx(
                'flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs transition-colors',
                active
                  ? 'border-brand-400/50 bg-brand-500/20 text-white'
                  : 'border-white/[0.08] bg-white/[0.03] text-ink-200 hover:bg-white/[0.07]',
              )}
            >
              <PresetIcon name={p.icon} className="size-3.5" />
              {p.name}
            </button>
          );
        })}
      </div>
    </Card>
  );
}

function VolumeCard() {
  const t = useT();
  const a = useStore((s) => s.settings!.audio);
  const patch = useStore((s) => s.patchAudio);
  const pct = (v: number) => fmtPct(v);
  return (
    <Card title={t('studio.volumes')} icon={<Volume2 className="size-4" />}>
      <div className="flex flex-col gap-5">
        <div className="grid grid-cols-2 gap-5">
          <LevelMeter source="input" label={t('studio.input')} />
          <LevelMeter source="output" label={t('studio.output')} />
        </div>
        <div className="grid grid-cols-1 gap-x-8 gap-y-4 md:grid-cols-2">
          <Slider
            label={t('studio.inputGain')}
            value={a.inputGainDb}
            min={-24}
            max={24}
            step={0.5}
            center={0}
            format={(v) => fmtDb(v)}
            onChange={(v) => patch({ inputGainDb: v })}
          />
          <Slider
            label={t('studio.micVolume')}
            value={a.micVolume}
            min={0}
            max={2}
            step={0.01}
            center={1}
            format={pct}
            onChange={(v) => patch({ micVolume: v })}
          />
          <Slider
            label={t('studio.outputVolume')}
            value={a.outputVolume}
            min={0}
            max={2}
            step={0.01}
            center={1}
            format={pct}
            onChange={(v) => patch({ outputVolume: v })}
          />
          <Slider
            label={t('studio.soundboardVolume')}
            value={a.soundboardVolume}
            min={0}
            max={2}
            step={0.01}
            center={0.8}
            format={pct}
            onChange={(v) => patch({ soundboardVolume: v })}
          />
        </div>
        <div className="rounded-2xl border border-white/[0.06] bg-white/[0.02] p-4">
          <Switch
            label={
              <span className="flex items-center gap-2">
                <Headphones className="size-4 text-brand-300" />
                {t('studio.monitor')}
              </span>
            }
            description={t('studio.monitorHint')}
            checked={a.monitorEnabled}
            onChange={(v) => patch({ monitorEnabled: v })}
          />
          <div className="mt-4">
            <Slider
              label={t('studio.monitorVolume')}
              value={a.monitorVolume}
              min={0}
              max={1.5}
              step={0.01}
              format={pct}
              onChange={(v) => patch({ monitorVolume: v })}
            />
          </div>
        </div>
      </div>
    </Card>
  );
}

function VirtualMicCard() {
  const t = useT();
  const devices = useStore((s) => s.devices);
  const a = useStore((s) => s.settings!.audio);
  const status = useStore((s) => s.status);
  const setWizardOpen = useStore((s) => s.setWizardOpen);
  const openSettings = useStore((s) => s.openSettings);
  const installed = devices?.virtualCable.installed ?? false;
  const selected = !!a.virtualOutput;
  const live = !!status.virtualOutput;
  const recording = devices?.virtualCable.recordingDevice?.name ?? 'CABLE Output (VB-Audio Virtual Cable)';
  return (
    <Card title={t('studio.virtualMic')} icon={<Cable className="size-4" />}>
      <div className="flex items-center gap-3">
        <Dot tone={!installed ? 'danger' : selected && live ? 'success' : selected ? 'brand' : 'warning'} />
        <span className="text-sm font-medium text-white">
          {!installed ? t('studio.vmMissing') : selected ? t('studio.vmReady') : t('studio.vmNotSelected')}
        </span>
      </div>
      {installed && (
        <div className="mt-4 rounded-2xl border border-cyan-400/15 bg-cyan-500/[0.06] p-4">
          <p className="text-xs text-ink-300">{t('studio.vmUseIn')}</p>
          <p className="mt-1.5 font-mono text-sm text-cyan-200">
            <bdi dir="ltr">{recording}</bdi>
          </p>
        </div>
      )}
      <div className="mt-4 flex flex-wrap gap-2">
        <Button variant="subtle" size="sm" onClick={() => setWizardOpen(true)}>
          {t('studio.openWizard')}
        </Button>
        <Button variant="ghost" size="sm" onClick={() => openSettings('devices')}>
          {t('settings.tab.devices')}
        </Button>
      </div>
    </Card>
  );
}

export default function Studio() {
  const t = useT();
  return (
    <div className="mx-auto max-w-[1400px]">
      <PageHeader title={t('studio.title')} subtitle={t('studio.subtitle')} />
      <div className="flex flex-col gap-5">
        <Hero />
        <div className="grid grid-cols-1 gap-5 xl:grid-cols-12">
          <div className="xl:col-span-7">
            <NoiseCard />
          </div>
          <div className="xl:col-span-5">
            <VoiceCard />
          </div>
          <div className="xl:col-span-7">
            <VolumeCard />
          </div>
          <div className="flex flex-col gap-5 xl:col-span-5">
            <VirtualMicCard />
            <MicTest />
          </div>
        </div>
        <Card title={t('common.advanced')} icon={<Sparkles className="size-4" />}>
          <AdvancedMic />
        </Card>
      </div>
    </div>
  );
}

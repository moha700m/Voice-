import { useEffect, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Cable,
  CircleCheck,
  ExternalLink,
  Headphones,
  Mic,
  Monitor,
  PartyPopper,
  RefreshCw,
} from 'lucide-react';
import { api } from '../lib/api';
import { useStore, useT } from '../lib/store';
import type { DeviceInfo, DeviceRef } from '../lib/types';
import { LevelMeter } from './audio';
import { Badge, Button, Modal, Select, Switch } from './ui';
import { cx } from '../lib/cx';

const STEPS = ['welcome', 'mic', 'cable', 'monitor', 'apps', 'done'] as const;
type Step = (typeof STEPS)[number];

const ref = (d: DeviceInfo | null | undefined): DeviceRef | null => (d ? { id: d.id, name: d.name } : null);

export default function SetupWizard() {
  const t = useT();
  const open = useStore((s) => s.wizardOpen);
  const devices = useStore((s) => s.devices);
  const audio = useStore((s) => s.settings?.audio);
  const status = useStore((s) => s.status);
  const patch = useStore((s) => s.patchAudio);
  const refresh = useStore((s) => s.refreshDevices);
  const startEngine = useStore((s) => s.startEngine);
  const complete = useStore((s) => s.completeWizard);
  const reportError = useStore((s) => s.reportError);
  const [step, setStep] = useState<Step>('welcome');
  const [checking, setChecking] = useState(false);

  useEffect(() => {
    if (open) setStep('welcome');
  }, [open]);

  const vc = devices?.virtualCable;
  // Pre-select CABLE Input as soon as it is detected.
  useEffect(() => {
    if (open && step === 'cable' && vc?.installed && vc.playbackDevice && !audio?.virtualOutput) {
      patch({ virtualOutput: ref(vc.playbackDevice) });
    }
  }, [open, step, vc, audio?.virtualOutput, patch]);

  if (!open || !devices || !audio) return null;
  const idx = STEPS.indexOf(step);
  const go = (d: number) => setStep(STEPS[Math.min(STEPS.length - 1, Math.max(0, idx + d))]);
  const close = () => complete();
  const monitorDev =
    devices.outputs.find((o) => o.id === audio.monitorOutput?.id) ?? devices.outputs.find((o) => o.isDefault);
  const speakerWarning =
    audio.monitorEnabled &&
    (monitorDev?.deviceType === 'speaker' || /speaker|مكبر/i.test(monitorDev?.name ?? ''));
  const running = status.state === 'running';

  const check = async () => {
    setChecking(true);
    await refresh();
    window.setTimeout(() => setChecking(false), 400);
  };

  const body: Record<Step, React.ReactNode> = {
    welcome: (
      <div className="flex flex-col items-center gap-5 py-4 text-center">
        <img src="/icon.png" alt="" className="size-20 rounded-3xl shadow-glow" />
        <h2 className="text-2xl font-bold text-white">{t('wiz.welcome.title')}</h2>
        <p className="max-w-lg text-sm leading-relaxed text-ink-300">{t('wiz.welcome.text')}</p>
        <div className="flex flex-wrap justify-center gap-2">
          {t('wiz.welcome.points')
            .split('|')
            .map((p) => (
              <Badge key={p} tone="brand">
                <CircleCheck className="size-3.5" />
                {p}
              </Badge>
            ))}
        </div>
      </div>
    ),
    mic: (
      <div className="flex flex-col gap-5">
        <Header icon={<Mic className="size-5" />} title={t('wiz.mic.title')} text={t('wiz.mic.text')} />
        <Select
          value={audio.input?.id ?? ''}
          onChange={(id) => patch({ input: ref(devices.inputs.find((d) => d.id === id)) })}
          options={[
            { value: '', label: t('common.default') },
            ...devices.inputs.filter((d) => !d.virtualKind).map((d) => ({ value: d.id, label: d.name })),
          ]}
        />
        <div className="rounded-2xl border border-white/[0.07] bg-white/[0.03] p-4">
          <LevelMeter source="input" label={t('wiz.mic.level')} />
          {!running && (
            <Button className="mt-4" variant="subtle" onClick={() => startEngine()}>
              {t('wiz.mic.test')}
            </Button>
          )}
        </div>
      </div>
    ),
    cable: (
      <div className="flex flex-col gap-5">
        <Header
          icon={<Cable className="size-5" />}
          title={t('wiz.cable.title')}
          text={vc?.installed ? t('wiz.cable.found') : t('wiz.cable.textMissing')}
        />
        {vc?.installed ? (
          <div className="flex flex-col gap-3">
            <div className="flex items-center gap-3 rounded-2xl border border-emerald-400/25 bg-emerald-500/10 p-4 text-sm text-emerald-100">
              <CircleCheck className="size-5 shrink-0" />
              <bdi dir="ltr" className="font-mono">
                {vc.playbackDevice?.name}
              </bdi>
            </div>
            <Select
              value={audio.virtualOutput?.id ?? ''}
              onChange={(id) => patch({ virtualOutput: ref(devices.outputs.find((d) => d.id === id)) })}
              options={[
                { value: '', label: t('settings.noVirtual') },
                ...devices.outputs.filter((d) => d.virtualKind).map((d) => ({ value: d.id, label: d.name })),
              ]}
            />
          </div>
        ) : (
          <div className="flex flex-col gap-4">
            <ol className="flex flex-col gap-2">
              {t('wiz.cable.steps')
                .split('|')
                .map((s, i) => (
                  <li
                    key={i}
                    className="flex gap-3 rounded-xl border border-white/[0.06] bg-white/[0.02] px-4 py-3 text-sm text-ink-200"
                  >
                    <span className="brand-gradient flex size-6 shrink-0 items-center justify-center rounded-full text-xs font-bold text-white">
                      {i + 1}
                    </span>
                    <span className="leading-relaxed">{s}</span>
                  </li>
                ))}
            </ol>
            <div className="flex flex-wrap gap-2">
              <Button
                variant="primary"
                icon={<ExternalLink className="size-4" />}
                onClick={() => api.openUrl('https://vb-audio.com/Cable/').catch(reportError)}
              >
                {t('wiz.cable.download')}
              </Button>
              <Button
                variant="secondary"
                icon={<RefreshCw className={cx('size-4', checking && 'animate-spin')} />}
                onClick={check}
              >
                {t('wiz.cable.check')}
              </Button>
            </div>
            <p className="text-xs text-ink-400">{t('wiz.cable.note')}</p>
          </div>
        )}
      </div>
    ),
    monitor: (
      <div className="flex flex-col gap-5">
        <Header
          icon={<Headphones className="size-5" />}
          title={t('wiz.monitor.title')}
          text={t('wiz.monitor.text')}
        />
        <Select
          value={audio.monitorOutput?.id ?? ''}
          onChange={(id) => patch({ monitorOutput: ref(devices.outputs.find((d) => d.id === id)) })}
          options={[
            { value: '', label: t('common.default') },
            ...devices.outputs.filter((d) => !d.virtualKind).map((d) => ({ value: d.id, label: d.name })),
          ]}
        />
        <Switch
          label={t('studio.monitor')}
          description={t('studio.monitorHint')}
          checked={audio.monitorEnabled}
          onChange={(v) => patch({ monitorEnabled: v })}
        />
        {speakerWarning && (
          <div className="flex gap-3 rounded-xl border border-amber-400/25 bg-amber-500/10 px-4 py-3 text-sm text-amber-100">
            <AlertTriangle className="mt-0.5 size-4 shrink-0" />
            {t('issue.monitor_on_speakers')}
          </div>
        )}
      </div>
    ),
    apps: (
      <div className="flex flex-col gap-4">
        <Header icon={<Monitor className="size-5" />} title={t('wiz.apps.title')} text={t('wiz.apps.text')} />
        {(['wiz.apps.discord', 'wiz.apps.obs', 'wiz.apps.zoom', 'wiz.apps.games'] as const).map((k) => (
          <div
            key={k}
            className="rounded-xl border border-white/[0.06] bg-white/[0.02] px-4 py-3 text-sm leading-relaxed text-ink-200"
          >
            {t(k)}
          </div>
        ))}
      </div>
    ),
    done: (
      <div className="flex flex-col items-center gap-5 py-6 text-center">
        <div className="brand-gradient flex size-16 items-center justify-center rounded-3xl text-white shadow-glow">
          <PartyPopper className="size-8" />
        </div>
        <h2 className="text-2xl font-bold text-white">{t('wiz.done.title')}</h2>
        <p className="max-w-md text-sm text-ink-300">{t('wiz.done.text')}</p>
        {!running && (
          <Button
            variant="primary"
            size="lg"
            onClick={async () => {
              await complete();
              await startEngine();
            }}
          >
            {t('wiz.done.start')}
          </Button>
        )}
      </div>
    ),
  };

  return (
    <Modal
      open
      wide
      onClose={close}
      title={
        <span className="flex items-center gap-3">
          {t('wiz.title')}
          <span className="text-xs font-normal text-ink-400">
            {t('wiz.step', { n: idx + 1, total: STEPS.length })}
          </span>
        </span>
      }
      footer={
        <div className="flex w-full items-center gap-2">
          <div className="me-auto flex gap-1.5">
            {STEPS.map((s, i) => (
              <span
                key={s}
                className={cx(
                  'h-1.5 rounded-full transition-all',
                  i === idx ? 'brand-gradient w-6' : i < idx ? 'w-3 bg-brand-400/60' : 'w-3 bg-white/10',
                )}
              />
            ))}
          </div>
          {step === 'cable' && !vc?.installed && (
            <Button variant="ghost" onClick={() => go(1)}>
              {t('wiz.cable.skip')}
            </Button>
          )}
          {idx > 0 && (
            <Button
              variant="ghost"
              icon={<ArrowLeft className="size-4 rtl:-scale-x-100" />}
              onClick={() => go(-1)}
            >
              {t('common.back')}
            </Button>
          )}
          {step === 'done' ? (
            <Button variant="secondary" onClick={close}>
              {t('common.done')}
            </Button>
          ) : (
            <Button variant="primary" onClick={() => go(1)} disabled={step === 'cable' && !vc?.installed}>
              {t('common.next')}
              <ArrowRight className="size-4 rtl:-scale-x-100" />
            </Button>
          )}
        </div>
      }
    >
      <div className="min-h-[340px]">{body[step]}</div>
    </Modal>
  );
}

function Header({ icon, title, text }: { icon: React.ReactNode; title: string; text: string }) {
  return (
    <div className="flex items-start gap-4">
      <div className="flex size-11 shrink-0 items-center justify-center rounded-2xl bg-brand-500/15 text-brand-300 ring-1 ring-brand-400/25">
        {icon}
      </div>
      <div>
        <h3 className="text-lg font-semibold text-white">{title}</h3>
        <p className="mt-1 text-sm leading-relaxed text-ink-300">{text}</p>
      </div>
    </div>
  );
}

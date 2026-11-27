import { useCallback, useEffect, useState } from 'react';
import { AlertTriangle, CircleCheck, Copy, Info, RefreshCw } from 'lucide-react';
import { api } from '../lib/api';
import { useStore, useT } from '../lib/store';
import { hasKey } from '../lib/i18n';
import { fmtMs, fmtPct } from '../lib/format';
import type { Diagnostics as Diag, StreamInfo } from '../lib/types';
import { Badge, Button, Dot } from './ui';
import { cx } from '../lib/cx';

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4 border-b border-white/[0.05] py-2 text-sm last:border-0">
      <span className="text-ink-300">{label}</span>
      <span className="min-w-0 truncate text-end text-ink-100">{children}</span>
    </div>
  );
}

function Stream({ label, s }: { label: string; s: StreamInfo | null }) {
  return (
    <Row label={label}>
      {s ? (
        <bdi dir="ltr" className="font-mono text-xs">
          {s.deviceName} · {s.sampleRate} Hz · {s.channels}ch · {s.sampleFormat}
          {s.bufferFrames ? ` · ${s.bufferFrames}f` : ''}
        </bdi>
      ) : (
        <span className="text-ink-400">—</span>
      )}
    </Row>
  );
}

export default function Diagnostics() {
  const t = useT();
  const reportError = useStore((s) => s.reportError);
  const [d, setD] = useState<Diag | null>(null);
  const [log, setLog] = useState('');
  const [copied, setCopied] = useState(false);
  const [loading, setLoading] = useState(false);

  const run = useCallback(async () => {
    setLoading(true);
    try {
      setD(await api.diagnostics());
      setLog(await api.logPath());
    } catch (e) {
      reportError(e);
    } finally {
      setLoading(false);
    }
  }, [reportError]);

  useEffect(() => {
    run();
  }, [run]);

  const copy = async () => {
    if (!d) return;
    await navigator.clipboard.writeText(JSON.stringify({ ...d, log }, null, 2));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  if (!d) return <p className="text-sm text-ink-300">{t('common.loading')}</p>;
  const s = d.stats;
  const tone =
    d.status.state === 'running'
      ? 'success'
      : d.status.state === 'recovering'
        ? 'warning'
        : d.status.state === 'error'
          ? 'danger'
          : 'neutral';

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap gap-2">
        <Button
          variant="secondary"
          icon={<RefreshCw className={cx('size-4', loading && 'animate-spin')} />}
          onClick={run}
        >
          {t('diag.run')}
        </Button>
        <Button
          variant="ghost"
          icon={copied ? <CircleCheck className="size-4" /> : <Copy className="size-4" />}
          onClick={copy}
        >
          {copied ? t('common.copied') : t('diag.copy')}
        </Button>
      </div>

      <section>
        <h4 className="mb-2 text-xs font-semibold text-ink-300">{t('diag.issues')}</h4>
        {d.issues.length === 0 ? (
          <div className="flex items-center gap-2 rounded-xl border border-emerald-400/20 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-200">
            <CircleCheck className="size-4" />
            {t('diag.noIssues')}
          </div>
        ) : (
          <div className="flex flex-col gap-2">
            {d.issues.map((i, k) => (
              <div
                key={k}
                className={cx(
                  'flex items-start gap-3 rounded-xl border px-4 py-3 text-sm',
                  i.severity === 'error' && 'border-rose-400/25 bg-rose-500/10 text-rose-100',
                  i.severity === 'warning' && 'border-amber-400/25 bg-amber-500/10 text-amber-100',
                  i.severity === 'info' && 'border-cyan-400/20 bg-cyan-500/10 text-cyan-100',
                )}
              >
                {i.severity === 'info' ? (
                  <Info className="mt-0.5 size-4 shrink-0" />
                ) : (
                  <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                )}
                <div>
                  <div>{hasKey(`issue.${i.code}`) ? t(`issue.${i.code}` as never) : i.detail}</div>
                  <div className="mt-1 text-xs opacity-70">
                    <bdi>{i.detail}</bdi>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <div className="grid grid-cols-1 gap-5 xl:grid-cols-2">
        <section className="rounded-2xl border border-white/[0.07] bg-white/[0.02] px-4 py-2">
          <h4 className="py-2 text-xs font-semibold text-ink-300">{t('diag.engine')}</h4>
          <Row label={t('diag.engine')}>
            <span className="inline-flex items-center gap-2">
              <Dot tone={tone} />
              <bdi dir="ltr">{d.status.state}</bdi>
            </span>
          </Row>
          {d.status.message && (
            <Row label="!">
              <bdi className="text-xs">{d.status.message}</bdi>
            </Row>
          )}
          <Stream label={t('diag.stream.input')} s={d.status.input} />
          <Stream label={t('diag.stream.virtual')} s={d.status.virtualOutput} />
          <Stream label={t('diag.stream.monitor')} s={d.status.monitor} />
          <Row label={t('diag.host')}>
            <bdi dir="ltr">{d.devices.host}</bdi>
          </Row>
          <Row label={t('diag.vbcable')}>
            {d.devices.virtualCable.installed ? (
              <Badge tone="success">{t('diag.installed')}</Badge>
            ) : (
              <Badge tone="danger">{t('diag.notInstalled')}</Badge>
            )}
          </Row>
        </section>

        <section className="rounded-2xl border border-white/[0.07] bg-white/[0.02] px-4 py-2">
          <h4 className="py-2 text-xs font-semibold text-ink-300">{t('diag.stats')}</h4>
          <Row label={t('engine.cpu')}>
            <bdi dir="ltr" className="font-mono text-xs">
              {fmtPct(s.dspLoad)} (peak {fmtPct(s.dspLoadPeak)})
            </bdi>
          </Row>
          <Row label={t('engine.latency')}>
            <bdi dir="ltr" className="font-mono text-xs">
              ~{fmtMs(s.totalLatencyMs)} (DSP {fmtMs(s.dspLatencyMs)})
            </bdi>
          </Row>
          <Row label={t('diag.buffer')}>
            <bdi dir="ltr" className="font-mono text-xs">
              {s.virtualFillMs.toFixed(1)} / {s.virtualTargetMs.toFixed(1)} ms
            </bdi>
          </Row>
          <Row label={t('diag.underruns')}>
            <bdi dir="ltr" className="font-mono text-xs">
              {s.virtualUnderruns} / {s.monitorUnderruns}
            </bdi>
          </Row>
          <Row label={t('diag.overruns')}>
            <bdi dir="ltr" className="font-mono text-xs">
              {s.virtualOverruns} / {s.monitorOverruns}
            </bdi>
          </Row>
          <Row label={t('diag.drift')}>
            <bdi dir="ltr" className="font-mono text-xs">
              {s.virtualDriftPpm.toFixed(0)} / {s.monitorDriftPpm.toFixed(0)} ppm
            </bdi>
          </Row>
          <Row label={t('diag.streamErrors')}>
            <bdi dir="ltr" className="font-mono text-xs">
              {s.streamErrors}
            </bdi>
          </Row>
        </section>
      </div>

      <section className="rounded-2xl border border-white/[0.07] bg-white/[0.02] p-4">
        <h4 className="mb-3 text-xs font-semibold text-ink-300">{t('diag.devices')}</h4>
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          {(['inputs', 'outputs'] as const).map((k) => (
            <div key={k} className="flex flex-col gap-1.5">
              {d.devices[k].map((dev) => (
                <div
                  key={dev.id}
                  className="flex items-center gap-2 rounded-lg bg-white/[0.03] px-3 py-2 text-xs"
                >
                  {dev.isDefault && <Badge tone="brand">★</Badge>}
                  {dev.virtualKind && <Badge tone="info">VB</Badge>}
                  <bdi className="min-w-0 flex-1 truncate text-ink-100">{dev.name}</bdi>
                  <bdi dir="ltr" className="shrink-0 font-mono text-ink-400">
                    {dev.defaultSampleRate ?? '?'} Hz · {dev.channels ?? '?'}ch
                  </bdi>
                </div>
              ))}
            </div>
          ))}
        </div>
      </section>

      {d.hotkeyErrors.length > 0 && (
        <section className="rounded-2xl border border-amber-400/20 bg-amber-500/10 p-4 text-xs text-amber-100">
          <h4 className="mb-2 font-semibold">{t('settings.hk.errors')}</h4>
          {d.hotkeyErrors.map((e, i) => (
            <div key={i}>
              <bdi dir="ltr">{e}</bdi>
            </div>
          ))}
        </section>
      )}

      <Row label={t('diag.log')}>
        <bdi dir="ltr" className="font-mono text-xs">
          {log}
        </bdi>
      </Row>
    </div>
  );
}

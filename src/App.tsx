import { useEffect, type ReactNode } from 'react';
import {
  AlertTriangle,
  AudioLines,
  Bookmark,
  CircleCheck,
  Info,
  LayoutGrid,
  Mic,
  MicOff,
  Settings2,
  SlidersHorizontal,
  X,
} from 'lucide-react';
import { useStore, useT, type Page } from './lib/store';
import { useMeterFrame } from './lib/meters';
import { isTauri } from './lib/api';
import { Dot } from './components/ui';
import { cx } from './lib/cx';
import Studio from './pages/Studio';
import Voices from './pages/Voices';
import Soundboard from './pages/Soundboard';
import Presets from './pages/Presets';
import Settings from './pages/Settings';
import SetupWizard from './components/SetupWizard';
import { fmtMs, fmtPct } from './lib/format';

const NAV: {
  page: Page;
  icon: ReactNode;
  key: 'nav.studio' | 'nav.voices' | 'nav.soundboard' | 'nav.presets' | 'nav.settings';
}[] = [
  { page: 'studio', icon: <AudioLines className="size-[18px]" />, key: 'nav.studio' },
  { page: 'voices', icon: <SlidersHorizontal className="size-[18px]" />, key: 'nav.voices' },
  { page: 'soundboard', icon: <LayoutGrid className="size-[18px]" />, key: 'nav.soundboard' },
  { page: 'presets', icon: <Bookmark className="size-[18px]" />, key: 'nav.presets' },
  { page: 'settings', icon: <Settings2 className="size-[18px]" />, key: 'nav.settings' },
];

function Sidebar() {
  const t = useT();
  const page = useStore((s) => s.page);
  const setPage = useStore((s) => s.setPage);
  const status = useStore((s) => s.status);
  const muted = useStore((s) => s.settings?.muted ?? false);
  const setMuted = useStore((s) => s.setMuted);
  const lang = useStore((s) => s.settings?.language ?? 'ar');
  const setLanguage = useStore((s) => s.setLanguage);
  const tone =
    status.state === 'running'
      ? 'success'
      : status.state === 'recovering'
        ? 'warning'
        : status.state === 'error'
          ? 'danger'
          : 'neutral';
  const stateText =
    status.state === 'running'
      ? t('engine.running')
      : status.state === 'recovering'
        ? t('engine.recovering')
        : status.state === 'error'
          ? t('engine.error')
          : t('engine.stopped');
  return (
    <aside className="flex w-[248px] shrink-0 flex-col border-e border-white/[0.06] bg-ink-950/60 backdrop-blur-xl">
      <div className="flex items-center gap-3 px-5 pt-6 pb-7">
        <img src="/icon.png" alt="" className="size-10 rounded-xl" draggable={false} />
        <div className="min-w-0">
          <div className="text-[15px] font-bold tracking-tight text-white">
            <bdi>Voice Studio</bdi>
          </div>
          <div className="truncate text-[11px] text-ink-300">{t('app.tagline')}</div>
        </div>
      </div>
      <nav className="flex flex-col gap-1 px-3">
        {NAV.map((n) => {
          const active = page === n.page;
          return (
            <button
              key={n.page}
              type="button"
              onClick={() => setPage(n.page)}
              className={cx(
                'group relative flex h-11 items-center gap-3 rounded-xl px-3.5 text-sm font-medium transition-all',
                active
                  ? 'bg-white/[0.07] text-white'
                  : 'text-ink-300 hover:bg-white/[0.04] hover:text-ink-100',
              )}
            >
              {active && <span className="brand-gradient absolute inset-y-2 start-0 w-1 rounded-full" />}
              <span className={cx(active ? 'text-brand-300' : 'text-ink-400 group-hover:text-ink-200')}>
                {n.icon}
              </span>
              {t(n.key)}
            </button>
          );
        })}
      </nav>
      <div className="mt-auto flex flex-col gap-3 p-4">
        <div className="rounded-2xl border border-white/[0.07] bg-white/[0.03] p-3">
          <div className="flex items-center gap-2 text-xs font-medium text-ink-100">
            <Dot tone={tone} />
            <span className="truncate">{stateText}</span>
          </div>
          {status.input && (
            <div className="mt-1.5 truncate text-[11px] text-ink-400">
              <bdi>{status.input.deviceName}</bdi>
            </div>
          )}
        </div>
        <button
          type="button"
          onClick={() => setMuted(!muted)}
          className={cx(
            'flex h-11 items-center justify-center gap-2 rounded-xl border text-sm font-semibold transition-colors',
            muted
              ? 'border-rose-400/40 bg-rose-500/15 text-rose-200 hover:bg-rose-500/25'
              : 'border-white/10 bg-white/[0.04] text-ink-100 hover:bg-white/[0.08]',
          )}
        >
          {muted ? <MicOff className="size-4" /> : <Mic className="size-4" />}
          {muted ? t('studio.unmute') : t('studio.mute')}
        </button>
        <div className="flex rounded-xl border border-white/[0.07] bg-ink-900/70 p-1 text-xs">
          {(['ar', 'en'] as const).map((l) => (
            <button
              key={l}
              type="button"
              onClick={() => setLanguage(l)}
              className={cx(
                'flex-1 rounded-lg py-1.5 font-medium transition-colors',
                lang === l ? 'bg-white/[0.1] text-white' : 'text-ink-400 hover:text-ink-200',
              )}
            >
              {l === 'ar' ? 'العربية' : 'English'}
            </button>
          ))}
        </div>
      </div>
    </aside>
  );
}

function TopStats() {
  const t = useT();
  const f = useMeterFrame(4);
  const status = useStore((s) => s.status);
  if (status.state !== 'running') return null;
  return (
    <div className="flex items-center gap-2">
      <span className="rounded-full border border-white/[0.07] bg-white/[0.03] px-3 py-1.5 text-[11px] text-ink-300">
        {t('engine.latency')}{' '}
        <bdi dir="ltr" className="font-mono text-ink-100">
          ~{fmtMs(f.latencyMs)}
        </bdi>
      </span>
      <span className="rounded-full border border-white/[0.07] bg-white/[0.03] px-3 py-1.5 text-[11px] text-ink-300">
        {t('engine.cpu')}{' '}
        <bdi dir="ltr" className="font-mono text-ink-100">
          {fmtPct(f.dspLoad)}
        </bdi>
      </span>
    </div>
  );
}

function Toasts() {
  const toasts = useStore((s) => s.toasts);
  const dismiss = useStore((s) => s.dismissToast);
  return (
    <div className="pointer-events-none fixed bottom-5 end-5 z-[60] flex w-[380px] flex-col gap-2">
      {toasts.map((t) => (
        <div
          key={t.id}
          className={cx(
            'surface-strong animate-slide-up pointer-events-auto flex items-start gap-3 px-4 py-3 text-sm shadow-2xl',
            t.kind === 'error' && 'border-rose-400/30',
            t.kind === 'warning' && 'border-amber-400/30',
            t.kind === 'success' && 'border-emerald-400/30',
          )}
        >
          <span className="mt-0.5">
            {t.kind === 'error' || t.kind === 'warning' ? (
              <AlertTriangle
                className={cx('size-4', t.kind === 'error' ? 'text-rose-300' : 'text-amber-300')}
              />
            ) : t.kind === 'success' ? (
              <CircleCheck className="size-4 text-emerald-300" />
            ) : (
              <Info className="size-4 text-cyan-300" />
            )}
          </span>
          <p className="flex-1 leading-relaxed text-ink-100">{t.text}</p>
          <button type="button" onClick={() => dismiss(t.id)} className="text-ink-400 hover:text-white">
            <X className="size-4" />
          </button>
        </div>
      ))}
    </div>
  );
}

export default function App() {
  const ready = useStore((s) => s.ready);
  const loadError = useStore((s) => s.loadError);
  const init = useStore((s) => s.init);
  const page = useStore((s) => s.page);
  const t = useT();
  useEffect(() => {
    init();
  }, [init]);

  if (!ready) {
    return (
      <div className="flex h-full items-center justify-center">
        <div className="flex flex-col items-center gap-4 text-ink-300">
          <img src="/icon.png" alt="" className="size-16 animate-pulse rounded-2xl" />
          <span className="text-sm">{loadError ?? t('common.loading')}</span>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="flex min-w-0 flex-1 flex-col">
        {!isTauri && (
          <div className="border-b border-amber-400/20 bg-amber-500/10 px-6 py-2 text-xs text-amber-200">
            {t('app.preview')}
          </div>
        )}
        <div className="flex items-center justify-end px-8 pt-4">
          <TopStats />
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-8 pb-10" key={page}>
          {page === 'studio' && <Studio />}
          {page === 'voices' && <Voices />}
          {page === 'soundboard' && <Soundboard />}
          {page === 'presets' && <Presets />}
          {page === 'settings' && <Settings />}
        </div>
      </main>
      <SetupWizard />
      <Toasts />
    </div>
  );
}

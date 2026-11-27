// Real-time visual components. They read meter frames directly in requestAnimationFrame and update
// the DOM/canvas imperatively, so 30 fps meter updates never re-render React trees.

import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  Baby,
  BookOpen,
  Bot,
  Cpu,
  Crosshair,
  Drama,
  Flame,
  Gamepad2,
  Megaphone,
  MessageCircle,
  Mic,
  Mountain,
  Orbit,
  Phone,
  Radio,
  RadioReceiver,
  RadioTower,
  Skull,
  Sparkles,
  Squirrel,
  Star,
  User,
  Waves,
  Wind,
  type LucideIcon,
} from 'lucide-react';
import { latestFrame, meterPosition, subscribeMeters } from '../lib/meters';
import { acceleratorFromEvent, prettyAccelerator } from '../lib/hotkey';
import { useT } from '../lib/store';
import {} from './ui';
import { cx } from '../lib/cx';

// ------------------------------------------------------------------ icons

const ICONS: Record<string, LucideIcon> = {
  mic: Mic,
  waves: Waves,
  mountain: Mountain,
  sparkles: Sparkles,
  user: User,
  baby: Baby,
  bot: Bot,
  orbit: Orbit,
  skull: Skull,
  flame: Flame,
  radio: Radio,
  phone: Phone,
  walkie: RadioReceiver,
  megaphone: Megaphone,
  balloon: Wind,
  squirrel: Squirrel,
  star: Star,
  cpu: Cpu,
  book: BookOpen,
  gamepad: Gamepad2,
  crosshair: Crosshair,
  broadcast: RadioTower,
  chat: MessageCircle,
  mask: Drama,
};

export function PresetIcon({ name, className }: { name: string; className?: string }) {
  const I = ICONS[name] ?? Sparkles;
  return <I className={className} />;
}

// ------------------------------------------------------------------ level meter

/** Horizontal level meter with RMS body and peak-hold marker. */
export function LevelMeter({ source, label }: { source: 'input' | 'output'; label?: ReactNode }) {
  const bar = useRef<HTMLDivElement>(null);
  const rmsBar = useRef<HTMLDivElement>(null);
  const peak = useRef<HTMLDivElement>(null);
  const readout = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let raf = 0;
    let held = 0;
    let heldAt = 0;
    let shown = 0;
    let target = 0;
    let rmsTarget = 0;
    let rmsShown = 0;
    const unsub = subscribeMeters((f) => {
      target = meterPosition(source === 'input' ? f.inputPeak : f.outputPeak);
      rmsTarget = meterPosition(source === 'input' ? f.inputRms : f.outputRms);
    });
    const tick = (now: number) => {
      shown = target > shown ? target : shown + (target - shown) * 0.18;
      rmsShown = rmsShown + (rmsTarget - rmsShown) * 0.25;
      if (shown >= held || now - heldAt > 1200) {
        held = shown;
        heldAt = now;
      }
      if (bar.current) bar.current.style.transform = `scaleX(${shown})`;
      if (rmsBar.current) rmsBar.current.style.transform = `scaleX(${rmsShown})`;
      if (peak.current) peak.current.style.insetInlineStart = `calc(${held * 100}% - 2px)`;
      if (readout.current) {
        const db = shown <= 0.001 ? '−∞' : `${Math.round(shown * 60 - 60)}`;
        readout.current.textContent = `${db} dB`;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(raf);
      unsub();
    };
  }, [source]);
  return (
    <div>
      {label && (
        <div className="mb-1.5 flex items-center justify-between text-xs text-ink-300">
          <span>{label}</span>
          <bdi dir="ltr" className="font-mono text-[11px] text-ink-200 tabular-nums">
            <span ref={readout}>−∞ dB</span>
          </bdi>
        </div>
      )}
      <div className="relative h-2.5 overflow-hidden rounded-full bg-white/[0.06]">
        <div
          ref={bar}
          className="meter-ramp absolute inset-0 origin-[left] rounded-full opacity-55 rtl:origin-[right]"
          style={{ transform: 'scaleX(0)' }}
        />
        <div
          ref={rmsBar}
          className="meter-ramp absolute inset-0 origin-[left] rounded-full rtl:origin-[right]"
          style={{ transform: 'scaleX(0)' }}
        />
        <div
          ref={peak}
          className="absolute top-0 h-full w-[3px] rounded-full bg-white/80"
          style={{ insetInlineStart: 0 }}
        />
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ waveform + spectrum

function setupCanvas(c: HTMLCanvasElement) {
  const dpr = window.devicePixelRatio || 1;
  const r = c.getBoundingClientRect();
  if (c.width !== Math.round(r.width * dpr) || c.height !== Math.round(r.height * dpr)) {
    c.width = Math.round(r.width * dpr);
    c.height = Math.round(r.height * dpr);
  }
  const ctx = c.getContext('2d')!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return { ctx, w: r.width, h: r.height };
}

/** Combined visualiser: mirrored spectrum bars behind a live waveform. */
export function Visualizer({ className }: { className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let raf = 0;
    let spectrum: number[] = [];
    let wave: number[] = [];
    const tick = () => {
      const c = canvas.current;
      if (c) {
        const f = latestFrame();
        const target = f.spectrum;
        if (spectrum.length !== target.length) spectrum = target.map(() => 0);
        spectrum = spectrum.map((v, i) => (target[i] > v ? target[i] : v + (target[i] - v) * 0.12));
        wave = f.waveform;
        const { ctx, w, h } = setupCanvas(c);
        ctx.clearRect(0, 0, w, h);
        const mid = h / 2;
        // Spectrum bars
        const n = spectrum.length || 40;
        const gap = 3;
        const bw = Math.max(2, (w - gap * (n - 1)) / n);
        const grad = ctx.createLinearGradient(0, 0, w, 0);
        grad.addColorStop(0, 'rgba(139,92,246,0.55)');
        grad.addColorStop(1, 'rgba(34,211,238,0.45)');
        ctx.fillStyle = grad;
        for (let i = 0; i < n; i++) {
          const v = spectrum[i] ?? 0;
          const bh = Math.max(2, v * (h * 0.46));
          const x = i * (bw + gap);
          ctx.beginPath();
          ctx.roundRect(x, mid - bh, bw, bh * 2, bw / 2);
          ctx.fill();
        }
        // Waveform
        const pts = wave.length / 2;
        if (pts > 1) {
          ctx.beginPath();
          for (let i = 0; i < pts; i++) {
            const x = (i / (pts - 1)) * w;
            const y = mid - wave[i * 2 + 1] * h * 0.9;
            if (i === 0) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
          }
          for (let i = pts - 1; i >= 0; i--) {
            const x = (i / (pts - 1)) * w;
            ctx.lineTo(x, mid - wave[i * 2] * h * 0.9);
          }
          ctx.closePath();
          ctx.fillStyle = 'rgba(255,255,255,0.85)';
          ctx.shadowColor = 'rgba(167,139,250,0.9)';
          ctx.shadowBlur = 12;
          ctx.fill();
          ctx.shadowBlur = 0;
        } else {
          ctx.fillStyle = 'rgba(255,255,255,0.18)';
          ctx.fillRect(0, mid - 0.5, w, 1);
        }
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);
  return <canvas ref={canvas} dir="ltr" className={cx('h-full w-full', className)} />;
}

// ------------------------------------------------------------------ power button

export function PowerButton({
  state,
  busy,
  onClick,
  label,
}: {
  state: 'stopped' | 'running' | 'recovering' | 'error';
  busy: boolean;
  onClick: () => void;
  label: string;
}) {
  const ring = useRef<HTMLDivElement>(null);
  const running = state === 'running';
  useEffect(() => {
    if (!running) return;
    let raf = 0;
    const tick = () => {
      const f = latestFrame();
      const lvl = meterPosition(f.outputPeak);
      if (ring.current)
        ring.current.style.boxShadow = `0 0 ${20 + lvl * 60}px ${lvl * 12}px rgba(139,92,246,${0.25 + lvl * 0.4})`;
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [running]);
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={busy}
      aria-pressed={running}
      className="group relative flex size-40 shrink-0 items-center justify-center rounded-full outline-none disabled:cursor-wait"
    >
      {running && (
        <>
          <span className="animate-pulse-ring absolute inset-0 rounded-full border-2 border-brand-400/60" />
          <span
            className="animate-pulse-ring absolute inset-0 rounded-full border-2 border-cyan-300/40"
            style={{ animationDelay: '1.2s' }}
          />
        </>
      )}
      <div
        ref={ring}
        className={cx(
          'absolute inset-2 rounded-full transition-all duration-300',
          running ? 'brand-gradient' : state === 'recovering' ? 'bg-amber-500/30' : 'bg-white/[0.06]',
        )}
      />
      <div
        className={cx(
          'relative flex size-28 flex-col items-center justify-center gap-1 rounded-full border transition-all duration-300 group-hover:scale-[1.03] group-active:scale-95',
          running ? 'border-white/30 bg-ink-950/30' : 'border-white/10 bg-ink-850',
        )}
      >
        <svg
          viewBox="0 0 24 24"
          className={cx('size-9', running ? 'text-white' : 'text-brand-300')}
          fill="none"
          stroke="currentColor"
          strokeWidth="2.2"
          strokeLinecap="round"
        >
          <path d="M12 3v8" />
          <path d="M6.3 6.6a8 8 0 1 0 11.4 0" />
        </svg>
        <span
          className={cx(
            'max-w-24 text-center text-[11px] leading-tight font-semibold',
            running ? 'text-white' : 'text-ink-200',
          )}
        >
          {label}
        </span>
      </div>
      {busy && (
        <span className="animate-spin-slow absolute inset-0 rounded-full border-2 border-transparent border-t-brand-300" />
      )}
    </button>
  );
}

// ------------------------------------------------------------------ hotkey input

export function HotkeyInput({
  value,
  onChange,
  conflict,
}: {
  value: string | null;
  onChange: (v: string | null) => void;
  conflict?: boolean;
}) {
  const t = useT();
  const [listening, setListening] = useState(false);
  useEffect(() => {
    if (!listening) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === 'Escape' && !e.ctrlKey && !e.altKey && !e.shiftKey) {
        setListening(false);
        return;
      }
      const acc = acceleratorFromEvent(e);
      if (acc) {
        onChange(acc);
        setListening(false);
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [listening, onChange]);
  return (
    <div className="flex items-center gap-2">
      <button
        type="button"
        onClick={() => setListening(true)}
        onBlur={() => setListening(false)}
        className={cx(
          'flex h-10 min-w-44 items-center justify-center rounded-xl border px-3 font-mono text-xs transition-colors',
          listening
            ? 'border-brand-400/60 bg-brand-500/15 text-brand-200'
            : conflict
              ? 'border-rose-400/50 bg-rose-500/10 text-rose-200'
              : 'border-white/10 bg-ink-850 text-ink-100 hover:border-white/20',
        )}
      >
        {listening ? (
          <span className="animate-pulse font-sans">{t('hk.listening')}</span>
        ) : value ? (
          <bdi dir="ltr">{prettyAccelerator(value)}</bdi>
        ) : (
          <span className="font-sans text-ink-400">{t('hk.record')}</span>
        )}
      </button>
      {value && (
        <button
          type="button"
          onClick={() => onChange(null)}
          className="text-xs text-ink-300 hover:text-white"
        >
          {t('hk.clear')}
        </button>
      )}
    </div>
  );
}

/** Small read-only key chip. */
export function KeyChip({ acc }: { acc: string | null | undefined }) {
  if (!acc) return null;
  return (
    <bdi
      dir="ltr"
      className="inline-flex items-center rounded-md border border-white/10 bg-ink-900 px-1.5 py-0.5 font-mono text-[10px] text-ink-200"
    >
      {prettyAccelerator(acc)}
    </bdi>
  );
}

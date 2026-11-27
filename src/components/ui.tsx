import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { ChevronDown, X } from 'lucide-react';
import { cx } from '../lib/cx';

// ------------------------------------------------------------------ Button

type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'subtle';

export function Button({
  children,
  variant = 'secondary',
  size = 'md',
  icon,
  className,
  ...rest
}: React.ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant;
  size?: 'sm' | 'md' | 'lg';
  icon?: ReactNode;
}) {
  const v: Record<ButtonVariant, string> = {
    primary:
      'brand-gradient text-white shadow-[0_8px_30px_-10px_rgba(139,92,246,0.8)] hover:brightness-110 active:brightness-95',
    secondary:
      'bg-white/[0.06] text-ink-100 border border-white/10 hover:bg-white/[0.1] hover:border-white/15',
    ghost: 'text-ink-200 hover:bg-white/[0.06] hover:text-white',
    subtle: 'bg-brand-500/15 text-brand-300 border border-brand-400/20 hover:bg-brand-500/25',
    danger: 'bg-rose-500/15 text-rose-300 border border-rose-400/20 hover:bg-rose-500/25',
  };
  const s = {
    sm: 'h-8 px-3 text-xs gap-1.5',
    md: 'h-10 px-4 text-sm gap-2',
    lg: 'h-12 px-6 text-base gap-2.5',
  }[size];
  return (
    <button
      type="button"
      className={cx(
        'inline-flex items-center justify-center rounded-xl font-medium whitespace-nowrap transition-all duration-150 disabled:cursor-not-allowed disabled:opacity-45',
        v[variant],
        s,
        className,
      )}
      {...rest}
    >
      {icon}
      {children}
    </button>
  );
}

export function IconButton({
  label,
  children,
  active,
  className,
  ...rest
}: React.ButtonHTMLAttributes<HTMLButtonElement> & { label: string; active?: boolean }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cx(
        'inline-flex size-9 shrink-0 items-center justify-center rounded-xl border transition-colors disabled:opacity-40',
        active
          ? 'border-brand-400/40 bg-brand-500/20 text-brand-200'
          : 'border-white/[0.07] bg-white/[0.03] text-ink-200 hover:bg-white/[0.08] hover:text-white',
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

// ------------------------------------------------------------------ Card

export function Card({
  title,
  subtitle,
  icon,
  actions,
  children,
  className,
  bodyClassName,
}: {
  title?: ReactNode;
  subtitle?: ReactNode;
  icon?: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
  className?: string;
  bodyClassName?: string;
}) {
  return (
    <section className={cx('surface animate-slide-up flex flex-col', className)}>
      {(title || actions) && (
        <header className="flex items-start gap-3 px-5 pt-5">
          {icon && (
            <div className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-white/[0.05] text-brand-300 ring-1 ring-white/[0.06]">
              {icon}
            </div>
          )}
          <div className="min-w-0 flex-1">
            {title && <h3 className="text-[15px] font-semibold text-white">{title}</h3>}
            {subtitle && <p className="mt-0.5 text-xs leading-relaxed text-ink-300">{subtitle}</p>}
          </div>
          {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
        </header>
      )}
      <div className={cx('flex-1 p-5', bodyClassName)}>{children}</div>
    </section>
  );
}

// ------------------------------------------------------------------ Switch

export function Switch({
  checked,
  onChange,
  label,
  description,
  disabled,
  size = 'md',
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label?: ReactNode;
  description?: ReactNode;
  disabled?: boolean;
  size?: 'sm' | 'md';
}) {
  const id = useId();
  const track = size === 'sm' ? 'h-5 w-9' : 'h-6 w-11';
  const knob = size === 'sm' ? 'size-4' : 'size-5';
  const shift = size === 'sm' ? 'translate-x-4 rtl:-translate-x-4' : 'translate-x-5 rtl:-translate-x-5';
  const control = (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx(
        'relative inline-flex shrink-0 items-center rounded-full p-0.5 transition-colors duration-200 disabled:opacity-40',
        track,
        checked ? 'brand-gradient' : 'bg-white/[0.12]',
      )}
    >
      <span
        className={cx(
          'rounded-full bg-white shadow-md transition-transform duration-200',
          knob,
          checked ? shift : 'translate-x-0',
        )}
      />
    </button>
  );
  if (!label) return control;
  return (
    <div className="flex items-center justify-between gap-4">
      <label htmlFor={id} className="min-w-0 cursor-pointer">
        <div className="text-sm font-medium text-ink-100">{label}</div>
        {description && <div className="mt-0.5 text-xs leading-relaxed text-ink-300">{description}</div>}
      </label>
      {control}
    </div>
  );
}

// ------------------------------------------------------------------ Slider

export function Slider({
  label,
  value,
  min,
  max,
  step = 0.01,
  onChange,
  format,
  disabled,
  center,
  icon,
  hint,
}: {
  label: ReactNode;
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (v: number) => void;
  format?: (v: number) => string;
  disabled?: boolean;
  /** Value treated as neutral (double-click resets to it). */
  center?: number;
  icon?: ReactNode;
  hint?: ReactNode;
}) {
  const id = useId();
  const fill = ((value - min) / (max - min)) * 100;
  return (
    <div className={cx('group', disabled && 'opacity-50')}>
      <div className="mb-1.5 flex items-center justify-between gap-3">
        <label htmlFor={id} className="flex min-w-0 items-center gap-2 text-[13px] text-ink-200">
          {icon && <span className="text-ink-300">{icon}</span>}
          <span className="truncate">{label}</span>
        </label>
        <bdi
          dir="ltr"
          className="shrink-0 rounded-md bg-white/[0.05] px-1.5 py-0.5 font-mono text-[11px] text-ink-100 tabular-nums"
        >
          {format ? format(value) : value.toFixed(2)}
        </bdi>
      </div>
      <input
        id={id}
        type="range"
        className="vs-range"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        style={{ ['--fill' as string]: `${fill}%` }}
        onChange={(e) => onChange(parseFloat(e.target.value))}
        onDoubleClick={() => center !== undefined && onChange(center)}
      />
      {hint && <p className="mt-1 text-[11px] text-ink-400">{hint}</p>}
    </div>
  );
}

// ------------------------------------------------------------------ Segmented

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  size = 'md',
  className,
}: {
  value: T;
  options: { value: T; label: ReactNode; icon?: ReactNode }[];
  onChange: (v: T) => void;
  size?: 'sm' | 'md' | 'lg';
  className?: string;
}) {
  const h = { sm: 'h-8 text-xs', md: 'h-10 text-sm', lg: 'h-12 text-[15px]' }[size];
  return (
    <div
      role="radiogroup"
      className={cx('flex w-full gap-1 rounded-2xl border border-white/[0.07] bg-ink-900/70 p-1', className)}
    >
      {options.map((o) => {
        const active = o.value === value;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(o.value)}
            className={cx(
              'flex flex-1 items-center justify-center gap-2 rounded-xl px-3 font-medium transition-all duration-200',
              h,
              active
                ? 'brand-gradient text-white shadow-[0_6px_20px_-8px_rgba(139,92,246,0.9)]'
                : 'text-ink-300 hover:bg-white/[0.05] hover:text-white',
            )}
          >
            {o.icon}
            {o.label}
          </button>
        );
      })}
    </div>
  );
}

// ------------------------------------------------------------------ Select

export function Select({
  label,
  value,
  options,
  onChange,
  hint,
  disabled,
}: {
  label?: ReactNode;
  value: string;
  options: { value: string; label: string; badge?: string }[];
  onChange: (v: string) => void;
  hint?: ReactNode;
  disabled?: boolean;
}) {
  const id = useId();
  return (
    <div>
      {label && (
        <label htmlFor={id} className="mb-1.5 block text-[13px] font-medium text-ink-200">
          {label}
        </label>
      )}
      <div className="relative">
        <select
          id={id}
          value={value}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value)}
          className="h-11 w-full cursor-pointer appearance-none rounded-xl border border-white/10 bg-ink-850 ps-3.5 pe-10 text-sm text-ink-100 transition-colors outline-none hover:border-white/20 focus:border-brand-400/60 disabled:opacity-50"
        >
          {options.map((o) => (
            <option key={o.value} value={o.value} className="bg-ink-800">
              {o.badge ? `${o.label}  •  ${o.badge}` : o.label}
            </option>
          ))}
        </select>
        <ChevronDown className="pointer-events-none absolute end-3 top-1/2 size-4 -translate-y-1/2 text-ink-300" />
      </div>
      {hint && <p className="mt-1.5 text-xs leading-relaxed text-ink-400">{hint}</p>}
    </div>
  );
}

// ------------------------------------------------------------------ Text input

export function TextInput({
  label,
  value,
  onChange,
  placeholder,
  autoFocus,
  onEnter,
}: {
  label?: ReactNode;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  autoFocus?: boolean;
  onEnter?: () => void;
}) {
  const id = useId();
  return (
    <div>
      {label && (
        <label htmlFor={id} className="mb-1.5 block text-[13px] font-medium text-ink-200">
          {label}
        </label>
      )}
      <input
        id={id}
        type="text"
        value={value}
        autoFocus={autoFocus}
        placeholder={placeholder}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => e.key === 'Enter' && onEnter?.()}
        className="h-11 w-full rounded-xl border border-white/10 bg-ink-850 px-3.5 text-sm text-ink-100 outline-none placeholder:text-ink-400 hover:border-white/20 focus:border-brand-400/60"
      />
    </div>
  );
}

// ------------------------------------------------------------------ Badge

export function Badge({
  children,
  tone = 'neutral',
  className,
}: {
  children: ReactNode;
  tone?: 'neutral' | 'brand' | 'success' | 'warning' | 'danger' | 'info';
  className?: string;
}) {
  const t = {
    neutral: 'bg-white/[0.06] text-ink-200 ring-white/10',
    brand: 'bg-brand-500/15 text-brand-300 ring-brand-400/25',
    success: 'bg-emerald-500/12 text-emerald-300 ring-emerald-400/25',
    warning: 'bg-amber-500/12 text-amber-300 ring-amber-400/25',
    danger: 'bg-rose-500/12 text-rose-300 ring-rose-400/25',
    info: 'bg-cyan-500/12 text-cyan-300 ring-cyan-400/25',
  }[tone];
  return (
    <span
      className={cx(
        'inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] font-medium ring-1 ring-inset',
        t,
        className,
      )}
    >
      {children}
    </span>
  );
}

export function Dot({ tone }: { tone: 'success' | 'warning' | 'danger' | 'neutral' | 'brand' }) {
  const c = {
    success: 'bg-emerald-400 shadow-[0_0_10px_rgba(52,211,153,0.9)]',
    warning: 'bg-amber-400 shadow-[0_0_10px_rgba(251,191,36,0.8)]',
    danger: 'bg-rose-400 shadow-[0_0_10px_rgba(251,113,133,0.8)]',
    neutral: 'bg-ink-400',
    brand: 'bg-brand-400 shadow-[0_0_10px_rgba(167,139,250,0.9)]',
  }[tone];
  return <span className={cx('inline-block size-2 shrink-0 rounded-full', c)} />;
}

// ------------------------------------------------------------------ Collapsible

export function Collapsible({
  title,
  icon,
  defaultOpen = false,
  right,
  children,
}: {
  title: ReactNode;
  icon?: ReactNode;
  defaultOpen?: boolean;
  right?: ReactNode;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="rounded-2xl border border-white/[0.07] bg-white/[0.02]">
      <div className="flex items-center gap-3 px-4 py-3">
        <button
          type="button"
          onClick={() => setOpen(!open)}
          className="flex min-w-0 flex-1 items-center gap-3 text-start"
          aria-expanded={open}
        >
          {icon && <span className="text-brand-300">{icon}</span>}
          <span className="flex-1 truncate text-sm font-medium text-ink-100">{title}</span>
          <ChevronDown
            className={cx('size-4 shrink-0 text-ink-300 transition-transform', open && 'rotate-180')}
          />
        </button>
        {right}
      </div>
      {open && <div className="animate-fade-in border-t border-white/[0.06] px-4 py-4">{children}</div>}
    </div>
  );
}

// ------------------------------------------------------------------ Modal

export function Modal({
  open,
  onClose,
  title,
  children,
  footer,
  wide,
}: {
  open: boolean;
  onClose: () => void;
  title?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  wide?: boolean;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);
  if (!open) return null;
  return (
    <div
      className="animate-fade-in fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6 backdrop-blur-sm"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        className={cx(
          'surface-strong animate-slide-up flex max-h-[90vh] w-full flex-col shadow-2xl',
          wide ? 'max-w-3xl' : 'max-w-md',
        )}
      >
        {title && (
          <div className="flex items-center gap-3 border-b border-white/[0.07] px-6 py-4">
            <h2 className="flex-1 text-base font-semibold text-white">{title}</h2>
            <IconButton label="×" onClick={onClose}>
              <X className="size-4" />
            </IconButton>
          </div>
        )}
        <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">{children}</div>
        {footer && (
          <div className="flex items-center justify-end gap-2 border-t border-white/[0.07] px-6 py-4">
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}

/** Small prompt dialog for names. */
export function PromptDialog({
  open,
  title,
  label,
  initial = '',
  confirm,
  cancel,
  onSubmit,
  onClose,
}: {
  open: boolean;
  title: string;
  label: string;
  initial?: string;
  confirm: string;
  cancel: string;
  onSubmit: (v: string) => void;
  onClose: () => void;
}) {
  const [value, setValue] = useState(initial);
  useEffect(() => {
    if (open) setValue(initial);
  }, [open, initial]);
  const submit = () => {
    if (value.trim()) {
      onSubmit(value.trim());
      onClose();
    }
  };
  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {cancel}
          </Button>
          <Button variant="primary" onClick={submit} disabled={!value.trim()}>
            {confirm}
          </Button>
        </>
      }
    >
      <TextInput label={label} value={value} onChange={setValue} autoFocus onEnter={submit} />
    </Modal>
  );
}

export function Empty({
  icon,
  title,
  hint,
  action,
}: {
  icon: ReactNode;
  title: string;
  hint?: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center justify-center gap-3 rounded-2xl border border-dashed border-white/10 px-6 py-14 text-center">
      <div className="flex size-14 items-center justify-center rounded-2xl bg-brand-500/10 text-brand-300 ring-1 ring-brand-400/20">
        {icon}
      </div>
      <div className="text-sm font-semibold text-white">{title}</div>
      {hint && <p className="max-w-sm text-xs leading-relaxed text-ink-300">{hint}</p>}
      {action}
    </div>
  );
}

export function PageHeader({
  title,
  subtitle,
  actions,
}: {
  title: string;
  subtitle?: string;
  actions?: ReactNode;
}) {
  return (
    <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 className="text-[28px] leading-tight font-bold tracking-tight text-white">{title}</h1>
        {subtitle && <p className="mt-1 text-sm text-ink-300">{subtitle}</p>}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
}

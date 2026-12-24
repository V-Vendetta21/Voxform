import { Icon, type IconName } from '@voxform/ui';
import { useEffect, useId, useRef, type ButtonHTMLAttributes, type ReactNode } from 'react';
import type { Param } from './types';

export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(' ');

type Btn = ButtonHTMLAttributes<HTMLButtonElement> & { icon?: IconName; tone?: 'primary' | 'plain' | 'danger' };

export function Button({ icon, tone = 'plain', className, children, ...rest }: Btn) {
  return (
    <button type="button" className={cx('btn', tone, className)} {...rest}>
      {icon && <Icon name={icon} size={16} />}
      {children}
    </button>
  );
}

export function IconButton({ icon, label, pressed, className, size = 18, ...rest }: Btn & { icon: IconName; label: string; pressed?: boolean; size?: number }) {
  return (
    <button type="button" className={cx('icon-btn', className)} aria-label={label} title={label} aria-pressed={pressed} {...rest}>
      <Icon name={icon} size={size} />
    </button>
  );
}

export function Toggle({ label, hint, value, onChange, disabled }: { label: string; hint?: ReactNode; value: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  const id = useId();
  return (
    <div className="row">
      <label htmlFor={id}>
        {label}
        {hint && <small>{hint}</small>}
      </label>
      <button id={id} type="button" role="switch" className="switch" aria-checked={value} disabled={disabled} onClick={() => onChange(!value)}>
        <span />
      </button>
    </div>
  );
}

export function Row({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="row" role="group" aria-label={label}>
      <span>
        {label}
        {hint && <small>{hint}</small>}
      </span>
      {children}
    </div>
  );
}

interface SliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
  /** Double click and the Delete key go here. */
  reset?: number;
  log?: boolean;
  format?: (v: number) => string;
  hint?: ReactNode;
  disabled?: boolean;
  hideLabel?: boolean;
}

const STEPS = 1000;

/** The fill grows from the neutral point, so "no effect" is visible at a glance. */
export function Slider({ label, value, min, max, onChange, reset, log, format = (v) => v.toFixed(2), hint, disabled, hideLabel }: SliderProps) {
  const id = useId();
  const to = (v: number) => (log ? Math.log(v / min) / Math.log(max / min) : (v - min) / (max - min));
  const from = (t: number) => (log ? min * (max / min) ** t : min + t * (max - min));
  const pos = Math.min(1, Math.max(0, to(value)));
  const origin = reset !== undefined && min < 0 && max > 0 ? to(0) : 0;
  const text = format(value);
  const back = () => reset !== undefined && onChange(reset);
  return (
    <div className={cx('slider', disabled && 'off')}>
      {!hideLabel && (
        <div className="slider-head">
          <label htmlFor={id}>{label}</label>
          <output htmlFor={id}>{text}</output>
        </div>
      )}
      <input
        id={id}
        type="range"
        min={0}
        max={STEPS}
        step={1}
        value={Math.round(pos * STEPS)}
        aria-label={hideLabel ? label : undefined}
        aria-valuetext={text}
        disabled={disabled}
        style={{ '--a': `${Math.min(pos, origin) * 100}%`, '--b': `${Math.max(pos, origin) * 100}%` } as React.CSSProperties}
        onChange={(e) => onChange(from(Number(e.target.value) / STEPS))}
        onDoubleClick={back}
        onKeyDown={(e) => (e.key === 'Delete' || e.key === 'Backspace') && back()}
      />
      {hint && <small>{hint}</small>}
    </div>
  );
}

export const percent = (v: number) => `${Math.round(v * 100)} %`;
export const db = (v: number) => `${v > 0 ? '+' : ''}${v.toFixed(1)} dB`;

export function formatParam(p: Param, v: number): string {
  const digits = Math.abs(p.max - p.min) > 200 ? 0 : Math.abs(p.max - p.min) > 20 ? 1 : 2;
  const sign = p.min < 0 && v > 0 ? '+' : '';
  if (p.unit === '' && p.min >= 0 && p.max <= 1) return percent(v);
  if (p.unit === 'Hz' && v >= 1000) return `${(v / 1000).toFixed(1)} kHz`;
  return `${sign}${v.toFixed(digits)}${p.unit ? ` ${p.unit}` : ''}`;
}

/** A modal that uses the platform's own focus handling. */
export function Dialog({ title, open, onClose, children, actions }: { title: string; open: boolean; onClose: () => void; children?: ReactNode; actions: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const d = ref.current!;
    if (open && !d.open) d.showModal();
    if (!open && d.open) d.close();
  }, [open]);
  return (
    <dialog ref={ref} aria-labelledby={id} onClose={onClose} onCancel={onClose}>
      {open && (
        <form method="dialog" onSubmit={(e) => e.preventDefault()}>
          <h2 id={id}>{title}</h2>
          {children}
          <div className="actions">{actions}</div>
        </form>
      )}
    </dialog>
  );
}

export function Empty({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="empty">
      <p>{children}</p>
      {action}
    </div>
  );
}

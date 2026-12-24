import { useRef, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react';
import './segmented.css';

/* Adapted from the SegmentedSwitch in Layerwake's Motion Gallery (MIT, see
   THIRD_PARTY_NOTICES.md): restyled, sizes and disabled state added. */

export interface SegmentedProps<T extends string> {
  options: readonly { value: T; label: ReactNode }[];
  value: T;
  onChange: (value: T) => void;
  /** Accessible name for the group. */
  label: string;
  className?: string;
  disabled?: boolean;
}

/** A radio group whose thumb slides to the chosen option. */
export function Segmented<T extends string>({ options, value, onChange, label, className = '', disabled }: SegmentedProps<T>) {
  const group = useRef<HTMLDivElement>(null);
  const index = Math.max(0, options.findIndex((o) => o.value === value));

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    if (!step || disabled) return;
    e.preventDefault();
    const next = (index + step + options.length) % options.length;
    onChange(options[next].value);
    group.current?.querySelectorAll<HTMLElement>('button')[next]?.focus();
  };

  return (
    <div
      ref={group}
      role="radiogroup"
      aria-label={label}
      aria-disabled={disabled}
      className={`vx-seg ${className}`}
      style={{ '--count': options.length, '--index': index } as CSSProperties}
      onKeyDown={onKeyDown}
    >
      <span className="vx-seg__thumb" aria-hidden="true" />
      {options.map((o) => (
        <button key={o.value} type="button" role="radio" disabled={disabled} aria-checked={o.value === value} tabIndex={o.value === value ? 0 : -1} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

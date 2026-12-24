import { Icon, type IconName } from '@voxform/ui';
import { useRef } from 'react';
import type { Go } from './App';
import { action, level, patch, useApp, useCard, useMeters, useMeterValue } from './api';
import { TIMELINE, type Unit } from './types';
import { cx } from './ui';
import { cleanupOn, headline } from './words';

/** The signal path, always visible: what goes in, what happens to it, where it goes. */
export function Strip({ go }: { go: Go }) {
  const snap = useApp((s) => s.snap);
  const { audio, active } = snap.settings;
  const voice = useCard(active.voice);
  const space = useCard(active.space);
  const { mic, route } = snap.status;
  const on = audio.running;
  const passing = on && mic.state === 'live';

  return (
    <footer className={cx('strip', on && 'on', audio.bypass && 'bypassed', audio.muted && 'muted')} aria-label="Signal path">
      <button type="button" className="power" aria-pressed={on} onClick={() => patch({ audio: { running: !on } })}>
        <Icon name="power" size={22} />
        <span className="sr">Voice changer </span>
        {on ? 'On' : 'Off'}
      </button>
      <div className="path">
        <p className="headline" role="status">
          {headline(snap)}
          <Delay show={passing && route.state === 'live'} />
        </p>
        <ol>
          <Node label="Microphone" text={mic.device ?? audio.input?.name ?? 'System default'} unit={mic} meter="mic" onClick={() => go('settings', 'audio')} />
          <Node
            label="Voice"
            text={snap.drafting ? 'Voice Lab draft' : (voice?.name ?? 'Transparent') + (active.voice === TIMELINE ? ` ${Math.round(active.age)}` : '')}
            live={passing && !audio.bypass}
            onClick={() => go(snap.drafting ? 'lab' : active.voice === TIMELINE ? 'timeline' : 'voices')}
          />
          <Node label="Soundspace" text={space?.name ?? (cleanupOn(audio.cleanup) ? 'Clean-up only' : 'None')} live={passing && !audio.bypass && !!space} onClick={() => go('space')} />
          <Node label="Route" text={route.device ?? audio.route?.name ?? 'Choose a route'} unit={route} meter="out" onClick={() => go('settings', 'audio')} />
        </ol>
      </div>
      <div className="quick">
        <Quick icon="monitor" label="Hear yourself" on={audio.monitor} onClick={() => action('monitor')} />
        <Quick icon="micOff" label="Mute" on={audio.muted} onClick={() => action('mute')} />
        <Quick icon="bypass" label="Bypass" on={audio.bypass} onClick={() => action('bypass')} />
      </div>
    </footer>
  );
}

function Delay({ show }: { show: boolean }) {
  const ms = useMeterValue((m) => Math.round(m.latency.total), 0);
  return show && ms > 0 ? <span className="delay" title="Estimated time from microphone to route">{ms} ms</span> : null;
}

export function Meter({ of, className }: { of: 'mic' | 'out'; className?: string }) {
  const bar = useRef<HTMLSpanElement>(null);
  const shown = useRef(0);
  useMeters((m) => {
    // Falls slowly so that short peaks can be seen.
    shown.current = Math.max(level(m[of]), shown.current - 0.05);
    const s = bar.current;
    if (!s) return;
    s.style.transform = `scaleX(${shown.current.toFixed(3)})`;
    s.dataset.hot = String(of === 'mic' ? m.mic > 0.89 : m.limiting > 0.3);
  });
  return (
    <span className={cx('meter', className)} aria-hidden="true">
      <span ref={bar} />
    </span>
  );
}

function Node({ label, text, unit, live, meter, onClick }: { label: string; text: string; unit?: Unit; live?: boolean; meter?: 'mic' | 'out'; onClick: () => void }) {
  const state = unit ? unit.state : live ? 'live' : 'off';
  return (
    <li data-state={state}>
      <button type="button" onClick={onClick}>
        <small>{label}</small>
        <span className="node-text">{text}</span>
        {state === 'waiting' && <span className="sr">, not available</span>}
      </button>
      {meter ? <Meter of={meter} /> : <span className="wire" aria-hidden="true" />}
    </li>
  );
}

function Quick({ icon, label, on, onClick }: { icon: IconName; label: string; on: boolean; onClick: () => void }) {
  return (
    <button type="button" aria-pressed={on} onClick={onClick}>
      <Icon name={icon} />
      {label}
    </button>
  );
}

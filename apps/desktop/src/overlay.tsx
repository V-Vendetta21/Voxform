import '@voxform/ui/tokens.css';
import './overlay.css';
import { Icon } from '@voxform/ui';
import { StrictMode, useRef } from 'react';
import { createRoot } from 'react-dom/client';
import { action, call, connect, patch, select, useApp, useCard, useLive, useMeters } from './api';
import { useLook } from './look';
import { NORMAL, TIMELINE } from './types';
import { cx, IconButton, Slider } from './ui';
import { headline } from './words';

const BARS = 5;

/** Same shape as the mark: five strokes that move with the output. */
function Pulse() {
  const box = useRef<SVGSVGElement>(null);
  const hist = useRef<number[]>(Array(BARS).fill(0));
  useMeters((m) => {
    // Gentler than the decibel scale of the meters, which would keep the bars near the top.
    hist.current = [Math.min(1, m.out ** 0.7 * 1.1), ...hist.current].slice(0, BARS);
    const h = hist.current;
    // Newest in the middle, older values towards the edges.
    [h[4], h[2], h[0], h[1], h[3]].forEach((v, i) => ((box.current!.children[i] as SVGPathElement).style.transform = `scaleY(${(0.12 + 0.88 * v).toFixed(2)})`));
  });
  return (
    <svg ref={box} className="pulse" viewBox="0 0 26 24" width={26} height={24} aria-hidden="true">
      {Array.from({ length: BARS }, (_, i) => (
        <path key={i} d={`M${3 + i * 5} 3V21`} />
      ))}
    </svg>
  );
}

export function Overlay() {
  const snap = useApp((s) => s.snap);
  const cards = useApp((s) => s.cards);
  const { audio, active, overlay, pins } = snap.settings;
  const voice = useCard(active.voice);
  const space = useCard(active.space);
  const [age, setAge] = useLive(active.age, (v) => patch({ active: { voice: TIMELINE, age: v } }));
  useLook();
  const on = audio.running && snap.status.mic.state === 'live';
  const pinned = pins.map((id) => cards.find((c) => c.id === id)).filter((c) => c !== undefined);
  const name = snap.drafting ? 'Voice Lab draft' : active.voice === NORMAL ? 'Your voice' : active.voice === TIMELINE ? `Timeline ${Math.round(active.age)}` : voice?.name;

  return (
    <div className={cx('ov', on && !audio.bypass && !audio.muted && 'live', overlay.click_through && 'through')} data-size={overlay.size} style={{ opacity: overlay.opacity }}>
      <div className="ov-bar" data-tauri-drag-region>
        <span className="ov-grip" data-tauri-drag-region title="Drag to move">
          <Pulse />
        </span>
        <IconButton icon="left" size={14} label="Previous voice" onClick={() => action('previous')} />
        <button type="button" className="ov-name" title={headline(snap)} onClick={() => patch({ overlay: { expanded: !overlay.expanded } })}>
          {audio.muted ? 'Muted' : audio.bypass ? 'Bypassed' : name}
          <small>{!audio.running ? 'Off' : overlay.click_through ? 'Click-through' : (space?.name ?? headline(snap).split('.')[0])}</small>
        </button>
        <IconButton icon="right" size={14} label="Next voice" onClick={() => action('next')} />
        <IconButton icon="bypass" label="Bypass" pressed={audio.bypass} onClick={() => action('bypass')} />
        <IconButton icon="micOff" label="Mute" pressed={audio.muted} onClick={() => action('mute')} />
        <IconButton icon={overlay.expanded ? 'collapse' : 'expand'} size={14} label={overlay.expanded ? 'Collapse' : 'Expand'} onClick={() => patch({ overlay: { expanded: !overlay.expanded } })} />
      </div>
      {overlay.expanded && (
        <div className="ov-more">
          <div className="ov-pins" role="group" aria-label="Pinned">
            <button type="button" aria-pressed={active.voice === NORMAL} onClick={() => select(NORMAL)}>
              Your voice
            </button>
            {pinned.map((c) => (
              <button key={c.id} type="button" className={cx(c.kind === 'soundspace' && 'is-space')} aria-pressed={c.id === (c.kind === 'soundspace' ? active.space : active.voice)} onClick={() => select(c.id)}>
                {c.kind === 'soundspace' && <Icon name="space" size={13} />}
                {c.name}
              </button>
            ))}
          </div>
          <Slider label="Timeline" value={age} min={10} max={100} reset={30} onChange={setAge} format={(v) => (active.voice === TIMELINE ? String(Math.round(v)) : 'Off')} />
          <div className="ov-foot">
            <button type="button" onClick={() => patch({ audio: { running: !audio.running } })}>
              <Icon name="power" size={15} />
              {audio.running ? 'Turn off' : 'Turn on'}
            </button>
            <button type="button" onClick={() => call('open_control', { page: null })}>
              <Icon name="window" size={15} />
              Control Center
            </button>
            <button type="button" onClick={() => patch({ overlay: { visible: false } })}>
              <Icon name="close" size={15} />
              Hide
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

const root = document.getElementById('root');
if (root && document.documentElement.classList.contains('overlay')) {
  void connect(false).then(() =>
    createRoot(root).render(
      <StrictMode>
        <Overlay />
      </StrictMode>,
    ),
  );
}

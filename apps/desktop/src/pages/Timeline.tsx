import { VoiceTrace } from '@voxform/ui';
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import type { Go } from '../App';
import { call, patch, report, select, useApp, useCard, useLive, useSettings } from '../api';
import { TIMELINE, type TimelineData } from '../types';
import { Button, cx, Dialog, percent, Slider } from '../ui';

export const NATURAL = 30;
const [FROM, TO] = [10, 100];
const W = 900;
const H = 260;
const x = (age: number) => ((age - FROM) / (TO - FROM)) * W;

/** The neutral point holds on a little, so it can be found without looking. */
export const detent = (age: number) => (Math.abs(age - NATURAL) < 1.6 ? NATURAL : age);

function curvePath(c: TimelineData['curves'][number]): string {
  const lo = Math.min(...c.values);
  const hi = Math.max(...c.values);
  const y = (v: number) => H - 18 - ((v - lo) / (hi - lo || 1)) * (H - 36);
  return c.values.map((v, i) => `${i ? 'L' : 'M'}${x(FROM + i).toFixed(1)} ${y(v).toFixed(1)}`).join('');
}

export function Timeline({ go }: { go: Go }) {
  const s = useSettings();
  const stages = useApp((a) => a.about.stages);
  const card = useCard(TIMELINE);
  const drafting = useApp((a) => a.snap.drafting);
  const active = s.active.voice === TIMELINE && !drafting;
  const live = useApp((a) => a.snap.status.mic.state === 'live');
  const [data, setData] = useState<TimelineData>();
  const [focus, setFocus] = useState<string>('voice.pitch');
  const [saving, setSaving] = useState(false);
  const [age, setAge] = useLive(s.active.age, (v) => patch({ active: { voice: TIMELINE, age: v } }));
  const [intensity, setIntensity] = useLive(s.active.intensity, (v) => patch({ active: { intensity: v } }));
  const svg = useRef<SVGSVGElement>(null);
  const before = useRef(false);

  useEffect(() => void call<TimelineData>('timeline', { id: TIMELINE }).then(setData), []);
  if (!data || !card) return null;

  const at = Math.round(age);
  const drag = (e: PointerEvent<SVGSVGElement>) => {
    if (e.type === 'pointermove' && !(e.buttons & 1)) return;
    const r = svg.current!.getBoundingClientRect();
    if (e.type === 'pointerdown') svg.current!.setPointerCapture(e.pointerId);
    setAge(detent(Math.min(TO, Math.max(FROM, FROM + ((e.clientX - r.left) / r.width) * (TO - FROM)))));
  };
  const keys = (e: KeyboardEvent) => {
    const step = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 10, PageDown: -10 }[e.key];
    const to = e.key === 'Home' ? FROM : e.key === 'End' ? TO : e.key === 'Delete' ? NATURAL : step ? Math.min(TO, Math.max(FROM, at + step)) : null;
    if (to === null) return;
    e.preventDefault();
    setAge(to);
  };
  const compare = (on: boolean) => {
    // Restores what was set before instead of assuming that bypass was off.
    if (on) before.current = s.audio.bypass;
    void patch({ audio: { bypass: on || before.current } });
  };
  const anchor = data.anchors.reduce((a, b) => (Math.abs(b[0] - age) < Math.abs(a[0] - age) ? b : a));
  const trace = data.traces.reduce((a, b) => (Math.abs(b[0] - age) < Math.abs(a[0] - age) ? b : a))[1];
  const curves = data.curves
    .filter((c) => Math.max(...c.values) !== Math.min(...c.values))
    .map((c) => {
      const [stage] = c.key.split('.');
      return stage === 'voice' ? c : { ...c, label: `${stages.find((x) => x.id === stage)?.label ?? stage}, ${c.label.toLowerCase()}` };
    })
    // Pitch and resonance matter most, so they come first.
    .sort((a, b) => Number(b.key.startsWith('voice.')) - Number(a.key.startsWith('voice.')));
  const chosen = curves.find((c) => c.key === focus) ?? curves[0];

  return (
    <div className="page timeline">
      <header className="bar">
        <h1>Timeline</h1>
        <div className="inline">
          <Button
            icon="bypass"
            onPointerDown={() => compare(true)}
            onPointerUp={() => compare(false)}
            onPointerCancel={() => compare(false)}
            onKeyDown={(e) => (e.key === ' ' || e.key === 'Enter') && !e.repeat && compare(true)}
            onKeyUp={(e) => (e.key === ' ' || e.key === 'Enter') && compare(false)}
          >
            Hold to compare
          </Button>
          <Button icon="reset" disabled={active && at === NATURAL} onClick={() => setAge(NATURAL)}>
            Natural
          </Button>
          <Button icon="plus" tone="primary" disabled={!active} onClick={() => setSaving(true)}>
            Save as voice
          </Button>
        </div>
      </header>

      <div className="dial">
        <p className="age" aria-hidden="true">
          {at}
        </p>
        <div>
          <h2>{at === NATURAL ? 'Your own voice' : anchor[1]}</h2>
          <p>{active ? 'Drag through the graph. Everything between the marks is interpolated live.' : 'Move the marker to switch the Timeline on.'}</p>
        </div>
        <VoiceTrace points={trace} width={260} height={70} className={cx('dial-trace', active && live && 'live')} />
      </div>

      <svg
        ref={svg}
        className={cx('graph', active && 'on')}
        viewBox={`0 0 ${W} ${H}`}
        preserveAspectRatio="none"
        role="slider"
        tabIndex={0}
        aria-label="Timeline position"
        aria-valuemin={FROM}
        aria-valuemax={TO}
        aria-valuenow={at}
        aria-valuetext={at === NATURAL ? `${at}, your own voice` : `${at}, ${anchor[1]}`}
        onPointerDown={drag}
        onPointerMove={drag}
        onKeyDown={keys}
      >
        {data.anchors.map(([a]) => (
          <path key={a} d={`M${x(a)} 0V${H}`} className={a === NATURAL ? 'natural' : 'tick'} />
        ))}
        {curves.map((c) => (
          <path key={c.key} d={curvePath(c)} className={cx('curve', c.key === chosen.key && 'chosen')} />
        ))}
        <path d={`M${x(age)} 0V${H}`} className="head" />
      </svg>
      <div className="scale" aria-hidden="true">
        {data.anchors.map(([a]) => (
          <button key={a} type="button" tabIndex={-1} className={cx(a === anchor[0] && Math.abs(a - age) < 0.6 && 'on')} style={{ left: `${(x(a) / W) * 100}%` }} onClick={() => setAge(a)}>
            {a}
          </button>
        ))}
      </div>

      <div className="columns">
        <section aria-label="What changes at this position">
          <h2>What changes</h2>
          <ul className="readings">
            {curves.map((c) => {
              const v = c.values[at - FROM];
              const digits = Math.max(...c.values.map(Math.abs)) >= 100 ? 0 : 2;
              return (
                <li key={c.key}>
                  <button type="button" aria-pressed={c.key === chosen.key} onClick={() => setFocus(c.key)}>
                    <span>{c.label}</span>
                    <output>
                      {v.toFixed(digits)} {c.unit}
                    </output>
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
        <section>
          <h2>{chosen.label}</h2>
          <p>{chosen.help}</p>
          <Slider label="Intensity" value={intensity} min={0} max={1} reset={1} onChange={setIntensity} format={percent} hint="How far the whole scale moves away from your own voice." />
          <p className="fine">
            {card.description} Numbers are positions on an effect scale. They do not describe how old anyone sounds or is.
          </p>
          {!active && (
            <Button onClick={() => select(TIMELINE)}>Use the Timeline</Button>
          )}
        </section>
      </div>
      <SaveAge open={saving} age={at} label={anchor[1]} onClose={() => setSaving(false)} go={go} />
    </div>
  );
}

function SaveAge({ open, age, label, onClose, go }: { open: boolean; age: number; label: string; onClose: () => void; go: Go }) {
  const s = useSettings();
  const [name, setName] = useState('');
  const [pin, setPin] = useState(true);
  useEffect(() => {
    if (open) setName(`${label} ${age}`.slice(0, 32));
  }, [open]);
  const save = async () => {
    const id = await call<string>('save_age', { name });
    if (!id) return;
    if (pin) await patch({ pins: [...s.pins, id] });
    onClose();
    report(`${name} is saved under Voices, Yours.`, true);
  };
  return (
    <Dialog
      title="Save this position as a voice"
      open={open}
      onClose={onClose}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={!name.trim()} onClick={save}>
            Save voice
          </Button>
        </>
      }
    >
      <label className="field">
        Name
        <input autoFocus maxLength={32} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && name.trim() && save()} />
      </label>
      <label className="check">
        <input type="checkbox" checked={pin} onChange={(e) => setPin(e.target.checked)} />
        Pin it for the overlay and shortcuts
      </label>
      <p className="fine">
        The current intensity becomes part of the voice. You can change every detail later in the{' '}
        <button type="button" className="link" onClick={() => (onClose(), go('lab'))}>
          Voice Lab
        </button>
        .
      </p>
    </Dialog>
  );
}

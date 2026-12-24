import { Segmented, SpaceTrace, VoiceTrace } from '@voxform/ui';
import { useMemo, useState } from 'react';
import { spaces, timeline, traceOf, voices } from './library';
import { hear, setAge, setSpace, setVoice, useDemo } from './player';

const W = 1000;
const H = 300;
const FROM = 10;

export function TimelineSection() {
  const demo = useDemo();
  const active = demo.voice === timeline.id && !demo.bypass;
  const { age } = demo;
  const [shown, setShown] = useState('voice.pitch');
  const curves = useMemo(
    () =>
      timeline.curves.map((c) => {
        const lo = Math.min(...c.values);
        const hi = Math.max(...c.values);
        const d = c.values.map((v, i) => `${i ? 'L' : 'M'}${((i * W) / 90).toFixed(1)} ${(H - 14 - ((v - lo) / (hi - lo || 1)) * (H - 28)).toFixed(1)}`).join('');
        return { ...c, d };
      }),
    [],
  );
  const curve = curves.find((c) => c.key === shown)!;
  const value = curve.values[age - FROM];
  const label = timeline.anchors.reduce((a, b) => (Math.abs(b[0] - age) < Math.abs(a[0] - age) ? b : a))[1];
  const CHIPS = ['voice.pitch', 'voice.formant', 'voice.tremor', 'voice.jitter', 'breath.amount', 'eq.high_db'];
  const chip = (key: string) => ({ 'breath.amount': 'Air', 'eq.high_db': 'Brightness', 'voice.formant': 'Resonance' })[key] ?? curves.find((c) => c.key === key)!.label;
  return (
    <section id="timeline" className="timeline">
      <div className="wrap">
        <div className="head">
          <h2>One voice, from 10 to 100.</h2>
          <p>The Timeline moves a dozen properties of your voice together, on smooth curves. You can stop anywhere, not only at the marks, and it follows while you are speaking.</p>
        </div>
        <div className="tl">
          <div className="tl-now">
            <output htmlFor="age">{age}</output>
            <p>
              <strong>{label}</strong>
              <span>
                {chip(shown)} {value > 0 && curve.unit !== '×' ? '+' : ''}
                {value.toFixed(2).replace('-', '−')} {curve.unit}
              </span>
            </p>
            <VoiceTrace points={traceOf(timeline.id, age)} width={220} height={64} className={active && demo.state === 'on' ? 'trace on' : 'trace'} />
          </div>
          <div className="tl-graph">
            <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
              {timeline.anchors.map(([a]) => (
                <path key={a} d={`M${((a - FROM) * W) / 90} 0V${H}`} className="grid" />
              ))}
              {curves.map((c) => (
                <path key={c.key} d={c.d} className={c.key === shown ? 'curve on' : 'curve'} />
              ))}
            </svg>
            <span className="tl-mark" style={{ left: `${((age - FROM) / 90) * 100}%` }} aria-hidden="true" />
            <input id="age" type="range" min={10} max={100} value={age} aria-label="Position on the Timeline" aria-valuetext={`${age}, ${label}`} onChange={(e) => setAge(+e.target.value)} onPointerUp={() => hear(() => {})} onKeyUp={(e) => e.key === 'Enter' && hear(() => setAge(age))} />
          </div>
          <div className="tl-scale" aria-hidden="true">
            {timeline.anchors.map(([a]) => (
              <span key={a}>{a}</span>
            ))}
          </div>
          <div className="picks" role="group" aria-label="Highlighted curve">
            {CHIPS.map((k) => (
              <button key={k} type="button" aria-pressed={k === shown} onClick={() => setShown(k)}>
                {chip(k)}
              </button>
            ))}
          </div>
        </div>
        <p className="fine">Drag through the graph to hear the clip change. This is a creative effect on an age-inspired scale. It does not estimate anyone’s age and is no model of how a certain person will sound.</p>
      </div>
    </section>
  );
}

export function SpaceSection() {
  const demo = useDemo();
  return (
    <section id="spaces">
      <div className="wrap">
        <div className="head">
          <h2>Say it somewhere else.</h2>
          <p>A Soundspace is a second effect behind the voice. The bars show how long a clap would last there, the line shows which frequencies get through.</p>
        </div>
        <ul className="spaces">
          {[null, ...spaces].map((s) => (
            <li key={s?.id ?? 'none'}>
              <button type="button" aria-pressed={demo.space === (s?.id ?? '')} onClick={() => hear(() => setSpace(s?.id ?? ''))}>
                <strong>{s?.name ?? 'Nowhere'}</strong>
                {s ? <SpaceTrace points={s.trace} width={240} height={52} className="trace" /> : <span className="trace flat" />}
                <span>{s?.description ?? 'Only the voice, as dry as your room is.'}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

const GROUPS = [
  { value: 'natural', label: 'Natural' },
  { value: 'character', label: 'Character' },
  { value: 'synthetic', label: 'Synthetic' },
  { value: 'cinematic', label: 'Cinematic' },
  { value: 'utility', label: 'Utility' },
] as const;

export function VoiceSection() {
  const demo = useDemo();
  const [group, setGroup] = useState<(typeof GROUPS)[number]['value']>('character');
  return (
    <section id="voices">
      <div className="wrap">
        <div className="head">
          <h2>{voices.length} voices, nobody’s copy.</h2>
          <p>Every voice was made for Voxform. They are characters, machines and moods, and none of them imitates a real person. Press one to hear it.</p>
        </div>
        <Segmented label="Kind of voice" className="groups" options={GROUPS} value={group} onChange={setGroup} />
        <ul className="voices">
          {voices
            .filter((v) => v.category === group)
            .map((v) => {
              const chosen = demo.voice === v.id && !demo.bypass;
              return (
                <li key={v.id}>
                  <button type="button" aria-pressed={chosen} onClick={() => hear(() => setVoice(v.id))}>
                    <VoiceTrace points={v.trace} width={240} height={60} className={chosen && demo.state === 'on' ? 'trace on' : 'trace'} />
                    <strong>{v.name}</strong>
                    <span>{v.description}</span>
                  </button>
                </li>
              );
            })}
        </ul>
        <p className="fine">
          Clip: “The Peacock and the Crane” from Fables of Aesop, <a href="https://archive.org/details/fables_of_aesop_2003_librivox">read for LibriVox</a>, public domain. The page runs the desktop engine, compiled to WebAssembly. Only noise suppression is left out.
        </p>
      </div>
    </section>
  );
}

import { Segmented } from '@voxform/ui';
import { useState } from 'react';
import type { Go } from '../App';
import { patch, select, useApp, useCard, useLive, useMeterValue, useSettings } from '../api';
import type { Cleanup } from '../types';
import { Button, db, Empty, percent, Slider, Toggle } from '../ui';
import { categoryName } from '../words';
import { Sheet, Source } from './Voices';

export function Soundspace({ go }: { go: Go }) {
  const s = useSettings();
  const cards = useApp((a) => a.cards);
  const live = useApp((a) => a.snap.status.mic.state === 'live' && !a.snap.settings.audio.bypass);
  const [cat, setCat] = useState('all');
  const card = useCard(s.active.space);
  const [intensity, setIntensity] = useLive(s.active.space_intensity, (v) => patch({ active: { space_intensity: v } }));
  const spaces = cards.filter((c) => c.kind === 'soundspace');
  const cats = [...new Set(spaces.map((c) => c.category))].filter((c) => c !== 'custom');
  const shown = cat === 'all' ? spaces : cat === 'yours' ? spaces.filter((c) => c.origin === 'user') : spaces.filter((c) => c.category === cat);

  return (
    <div className="split">
      <section>
        <header className="bar">
          <h1>Soundspace</h1>
          <Button icon="close" disabled={!s.active.space} onClick={() => patch({ active: { space: null } })}>
            No space
          </Button>
        </header>
        <div className="tabs" role="group" aria-label="Show">
          {['all', ...cats, 'yours'].map((t) => (
            <button key={t} type="button" aria-pressed={cat === t} onClick={() => setCat(t)}>
              {t === 'all' ? 'All' : t === 'yours' ? 'Yours' : categoryName(t)}
            </button>
          ))}
        </div>
        {shown.length ? <Sheet cards={shown} active={s.active.space} live={live} onPick={select} /> : <Empty>Save a chain as a soundspace in the Voice Lab and it appears here.</Empty>}
        <div className="space-now">
          <div>
            <h2>{card?.name ?? 'No space selected'}</h2>
            <p>{card?.description ?? 'A soundspace places any voice somewhere else: a hall, a radio, a ship. It works on top of the voice you use.'}</p>
          </div>
          {card && (
            <div>
              <Slider label="Intensity" value={intensity} min={0} max={1} reset={1} onChange={setIntensity} format={percent} />
              <Source card={card}>
                <button type="button" className="link" onClick={() => go('lab', card.id)}>
                  Open in Voice Lab
                </button>
              </Source>
            </div>
          )}
        </div>
      </section>
      <CleanupPanel />
    </div>
  );
}

function CleanupPanel() {
  const { cleanup } = useSettings().audio;
  const [c, set] = useLive<Cleanup>(cleanup, (v) => patch({ audio: { cleanup: v } }));
  const put = (part: Partial<Cleanup>) => set({ ...c, ...part });
  const open = useMeterValue((m) => m.gate_open, true);
  const flat = !c.eq_low && !c.eq_mid && !c.eq_high;
  return (
    <aside aria-label="Microphone clean-up" className="cleanup">
      <h2>Microphone clean-up</h2>
      <p>Works before the voice, whichever one is selected.</p>
      <Toggle label="Speech clarity" hint="One switch for calls: more presence, even loudness." value={c.clarity} onChange={(clarity) => put({ clarity })} />
      <div className="row stacked" role="group" aria-label="Noise suppression">
        <span>
          Noise suppression
          <small>Fans, keyboards and hum. Adds about 10 ms.</small>
        </span>
        <Segmented
          label="Noise suppression"
          value={c.denoise === 0 ? 'off' : c.denoise < 0.65 ? 'light' : c.denoise < 0.95 ? 'medium' : 'full'}
          onChange={(v) => put({ denoise: { off: 0, light: 0.5, medium: 0.8, full: 1 }[v] })}
          options={[
            { value: 'off', label: 'Off' },
            { value: 'light', label: 'Light' },
            { value: 'medium', label: 'Medium' },
            { value: 'full', label: 'Full' },
          ]}
        />
      </div>
      <Toggle label="Noise gate" hint={c.gate ? (open ? 'Open, you are heard.' : 'Closed, below the threshold.') : 'Silence between sentences.'} value={c.gate} onChange={(gate) => put({ gate })} />
      {c.gate && <Slider label="Gate threshold" value={c.gate_db} min={-70} max={-20} reset={-48} format={db} onChange={(gate_db) => put({ gate_db })} />}
      <Toggle label="Low cut" hint="Removes rumble, desk knocks and breath thumps." value={c.low_cut} onChange={(low_cut) => put({ low_cut })} />
      {c.low_cut && <Slider label="Low cut frequency" value={c.low_cut_hz} min={40} max={200} log reset={80} format={(v) => `${v.toFixed(0)} Hz`} onChange={(low_cut_hz) => put({ low_cut_hz })} />}
      <Slider label="Levelling" value={c.compress} min={0} max={1} reset={0} format={(v) => (v === 0 ? 'Off' : percent(v))} hint="Lifts quiet words and holds back loud ones." onChange={(compress) => put({ compress: compress < 0.02 ? 0 : compress })} />
      <div className="eq">
        <div className="slider-head">
          <span>Tone</span>
          <button type="button" className="link" disabled={flat} onClick={() => put({ eq_low: 0, eq_mid: 0, eq_high: 0 })}>
            Flat
          </button>
        </div>
        <Slider label="Low" value={c.eq_low} min={-12} max={12} reset={0} format={db} onChange={(eq_low) => put({ eq_low })} />
        <Slider label="Mid" value={c.eq_mid} min={-12} max={12} reset={0} format={db} onChange={(eq_mid) => put({ eq_mid })} />
        <Slider label="High" value={c.eq_high} min={-12} max={12} reset={0} format={db} onChange={(eq_high) => put({ eq_high })} />
      </div>
    </aside>
  );
}

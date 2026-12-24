import { Icon, SpaceTrace, VoiceTrace } from '@voxform/ui';
import { useMemo, useState, type KeyboardEvent, type ReactNode } from 'react';
import type { Go } from '../App';
import { call, patch, select, useApp, useCard, useLive, useSettings } from '../api';
import { NORMAL, TIMELINE, type Card, type Settings } from '../types';
import { Button, cx, Dialog, Empty, IconButton, percent, Slider } from '../ui';
import { categoryName, ORIGINS } from '../words';

export const togglePin = (s: Settings, id: string) => patch({ pins: s.pins.includes(id) ? s.pins.filter((p) => p !== id) : [...s.pins, id] });

/** Arrow keys move between cells in the visual grid; Tab leaves it. */
function moveInGrid(e: KeyboardEvent<HTMLUListElement>) {
  const cells = [...e.currentTarget.querySelectorAll<HTMLElement>('.cell-main')];
  const at = cells.indexOf(document.activeElement as HTMLElement);
  if (at < 0) return;
  const top = cells[at].getBoundingClientRect().top;
  const row = cells.filter((c) => Math.abs(c.getBoundingClientRect().top - top) < 4).length;
  const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: row, ArrowUp: -row }[e.key];
  if (!step || !cells[at + step]) return;
  e.preventDefault();
  cells[at + step].focus();
}

export function Sheet({ cards, active, live, onPick }: { cards: Card[]; active: string | null; live: boolean; onPick: (id: string) => void }) {
  const s = useSettings();
  return (
    <ul className="sheet" onKeyDown={moveInGrid}>
      {cards.map((c) => {
        const on = c.id === active;
        const pin = s.pins.indexOf(c.id);
        return (
          <li key={c.id} className={cx('cell', on && 'on', on && live && 'live')}>
            <button type="button" className="cell-main" aria-pressed={on} onClick={() => onPick(c.id)} title={c.description}>
              {c.kind === 'soundspace' ? <SpaceTrace points={c.trace} /> : <VoiceTrace points={c.trace} />}
              <span className="cell-name">
                {c.name}
                {c.experimental && <em>experimental</em>}
              </span>
              <span className="cell-tags">{c.tags.slice(0, 2).join(', ')}</span>
            </button>
            <IconButton
              icon="pin"
              size={15}
              className="pin"
              label={pin >= 0 ? `Unpin ${c.name}` : `Pin ${c.name}`}
              pressed={pin >= 0}
              onClick={() => togglePin(s, c.id)}
            />
          </li>
        );
      })}
    </ul>
  );
}

export function Voices({ go }: { go: Go }) {
  const s = useSettings();
  const cards = useApp((a) => a.cards);
  const news = useApp((a) => a.news);
  const live = useApp((a) => a.snap.status.mic.state === 'live' && !a.snap.settings.audio.bypass);
  const [query, setQuery] = useState('');
  const [cat, setCat] = useState('all');

  const voices = useMemo(() => cards.filter((c) => c.kind !== 'soundspace' && c.id !== NORMAL), [cards]);
  const cats = useMemo(() => [...new Set(voices.map((c) => c.category))].filter((c) => c !== 'timeline'), [voices]);
  const q = query.trim().toLowerCase();
  const shown = useMemo(() => {
    const order = (ids: string[]) => ids.map((id) => voices.find((v) => v.id === id)).filter((v) => v !== undefined);
    const base =
      cat === 'pinned' ? order(s.pins) : cat === 'recent' ? order(s.recent) : cat === 'yours' ? voices.filter((v) => v.origin === 'user') : cat === 'all' ? voices : voices.filter((v) => v.category === cat);
    return q ? base.filter((v) => [v.name, v.description, categoryName(v.category), ...v.tags].join(' ').toLowerCase().includes(q)) : base;
  }, [voices, cat, q, s.pins, s.recent]);

  const fresh = news?.index.packs.filter((p) => !news.installed.includes(p.id)) ?? [];
  const tabs = ['all', 'pinned', 'recent', ...cats.filter((c) => c !== 'custom'), 'yours'];
  const tabName: Record<string, string> = { all: 'All', pinned: 'Pinned', recent: 'Recent', yours: 'Yours' };

  return (
    <div className="split">
      <section>
        <header className="bar">
          <h1>Voices</h1>
          <label className="search">
            <Icon name="search" size={16} />
            <input type="search" placeholder="Search voices" aria-label="Search voices" value={query} onChange={(e) => setQuery(e.target.value)} />
          </label>
        </header>
        <div className="tabs" role="group" aria-label="Show">
          {tabs.map((t) => (
            <button key={t} type="button" aria-pressed={cat === t} onClick={() => setCat(t)}>
              {tabName[t] ?? categoryName(t)}
            </button>
          ))}
        </div>
        {fresh.length > 0 && (
          <button type="button" className="news-line" onClick={() => go('settings', 'packs')}>
            New: {fresh.map((p) => p.title).join(', ')}
            <Icon name="right" size={14} />
          </button>
        )}
        {shown.length ? (
          <Sheet cards={shown} active={s.active.voice} live={live} onPick={select} />
        ) : (
          <Empty action={cat === 'yours' && !q && <Button icon="plus" onClick={() => go('lab')}>Open Voice Lab</Button>}>
            {q ? `Nothing matches “${query.trim()}”.` : cat === 'pinned' ? 'Pin a voice to keep it here, in the overlay and on a shortcut.' : cat === 'recent' ? 'Voices you use appear here.' : 'Voices you build in the Voice Lab appear here.'}
          </Empty>
        )}
      </section>
      <Detail go={go} />
    </div>
  );
}

function Detail({ go }: { go: Go }) {
  const s = useSettings();
  const card = useCard(s.active.voice);
  const drafting = useApp((a) => a.snap.drafting);
  const [intensity, setIntensity] = useLive(s.active.intensity, (v) => patch({ active: { intensity: v } }));
  if (!card) return null;
  const normal = card.id === NORMAL;
  return (
    <aside aria-label="Selected voice">
      <VoiceTrace points={card.trace} width={260} height={84} className="big-trace" />
      <h2>{normal ? 'Your own voice' : card.name}</h2>
      <p>{normal ? 'No effect is selected. Pick a voice to change how you sound.' : card.description}</p>
      {drafting && (
        <p className="note">
          The Voice Lab is playing an unsaved draft. <button type="button" className="link" onClick={() => call('draft', { preset: null })}>Return to {card.name}</button>
        </p>
      )}
      {!normal && (
        <>
          <Slider label="Intensity" value={intensity} min={0} max={1} reset={1} onChange={setIntensity} format={percent} />
          <div className="stack">
            {card.id === TIMELINE ? (
              <Button icon="timeline" onClick={() => go('timeline')}>Open Timeline</Button>
            ) : (
              <Button icon="lab" onClick={() => go('lab', card.id)}>{card.origin === 'user' ? 'Edit in Voice Lab' : 'Open a copy in Voice Lab'}</Button>
            )}
            <Button icon="mic" onClick={() => select(NORMAL)}>Back to my voice</Button>
          </div>
          <Source card={card} />
        </>
      )}
    </aside>
  );
}

export function Source({ card, children }: { card: Card; children?: ReactNode }) {
  const [asking, setAsking] = useState(false);
  return (
    <div className="source">
      <p>
        {ORIGINS[card.origin]}
        {card.origin !== 'bundled' && card.origin !== 'user' && `, by ${card.author}`}. {card.license}.
      </p>
      {card.attribution && <p>{card.attribution}</p>}
      {children}
      <div className="inline">
        <button type="button" className="link" onClick={() => call('export_preset', { id: card.id })}>
          Export
        </button>
        {card.origin === 'user' && (
          <button type="button" className="link danger" onClick={() => setAsking(true)}>
            Delete
          </button>
        )}
      </div>
      <Dialog
        title={`Delete ${card.name}?`}
        open={asking}
        onClose={() => setAsking(false)}
        actions={
          <>
            <Button onClick={() => setAsking(false)}>Keep it</Button>
            <Button tone="danger" onClick={() => call('delete_preset', { id: card.id }).then(() => setAsking(false))}>
              Delete
            </Button>
          </>
        }
      >
        <p>The preset file is removed from this computer. Export it first if you may want it back.</p>
      </Dialog>
    </div>
  );
}

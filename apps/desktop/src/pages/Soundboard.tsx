import { Icon, Segmented } from '@voxform/ui';
import { useMemo, useRef, useState, type PointerEvent } from 'react';
import { call, patch, report, useApp, useLive, useMeterValue, useSettings } from '../api';
import { Shortcut } from '../Shortcut';
import type { Sound } from '../types';
import { Button, cx, Dialog, Empty, IconButton, percent, Slider } from '../ui';

const ROUTES = { voice: 'Everyone, changed like my voice.', direct: 'Everyone, unchanged.', monitor: 'Only my headphones.' };

export function Soundboard() {
  const { sounds, collections } = useApp((a) => a.board);
  const s = useSettings();
  const audible = useApp((a) => a.snap.status.route.state === 'live' || a.snap.status.monitor.state === 'live');
  const playing = useMeterValue((m) => m.playing.join(), '')
    .split(',')
    .map(Number);
  const [query, setQuery] = useState('');
  const [tab, setTab] = useState<'all' | 'favourites' | number>('all');
  const [picked, setPicked] = useState<number | null>(null);
  const [naming, setNaming] = useState<{ id: number | null; name: string } | null>(null);
  const [volume, setVolume] = useLive(s.audio.sound_level, (v) => patch({ audio: { sound_level: v } }));
  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => sounds.filter((x) => (tab === 'all' || (tab === 'favourites' ? x.favourite : x.collection === tab)) && (!q || [x.name, ...x.tags].join(' ').toLowerCase().includes(q))),
    [sounds, tab, q],
  );
  const chosen = sounds.find((x) => x.id === picked);
  const open = collections.find((c) => c.id === tab);

  const add = async () => {
    const errors = await call<string[]>('import_sounds', { collection: typeof tab === 'number' ? tab : null });
    errors?.forEach((e) => report(e));
  };
  const saveName = async () => {
    if (!naming?.name.trim()) return;
    if (naming.id === null) {
      const id = await call<number>('add_collection', { name: naming.name });
      if (id) setTab(id);
    } else await call('rename_collection', { id: naming.id, name: naming.name });
    setNaming(null);
  };

  return (
    <div className={cx('split', !chosen && 'single')}>
      <section>
        <header className="bar">
          <h1>Soundboard</h1>
          <label className="search">
            <Icon name="search" size={16} />
            <input type="search" placeholder="Search sounds and tags" aria-label="Search sounds and tags" value={query} onChange={(e) => setQuery(e.target.value)} />
          </label>
          <Button icon="plus" tone="primary" onClick={add}>
            Add sounds
          </Button>
        </header>
        <div className="tabs" role="group" aria-label="Collections">
          <button type="button" aria-pressed={tab === 'all'} onClick={() => setTab('all')}>
            All
          </button>
          <button type="button" aria-pressed={tab === 'favourites'} onClick={() => setTab('favourites')}>
            Favourites
          </button>
          {collections.map((c) => (
            <button key={c.id} type="button" aria-pressed={tab === c.id} onClick={() => setTab(c.id)}>
              {c.name}
            </button>
          ))}
          <IconButton icon="plus" size={15} label="New collection" onClick={() => setNaming({ id: null, name: '' })} />
          {open && (
            <span className="tab-tools">
              <button type="button" className="link" onClick={() => setNaming({ id: open.id, name: open.name })}>
                Rename
              </button>
              <button type="button" className="link" onClick={() => call('delete_collection', { id: open.id }).then(() => setTab('all'))} title="The sounds stay on the board">
                Remove collection
              </button>
            </span>
          )}
        </div>
        <div className="board-bar">
          <Slider label="Volume of all sounds" value={volume} min={0} max={1} reset={0.8} onChange={setVolume} format={percent} />
          <Button icon="stop" disabled={!playing[0]} onClick={() => call('action', { name: 'stop_sounds' })}>
            Stop all
          </Button>
        </div>
        {shown.length ? (
          <ul className="pads">
            {shown.map((x) => {
              const on = playing.includes(x.id);
              return (
                <li key={x.id} className={cx('pad', on && 'playing', x.id === picked && 'on')}>
                  <button type="button" className="pad-play" disabled={!audible && !on} onClick={() => call(on ? 'stop_sound' : 'play_sound', { id: x.id })}>
                    <Icon name={on ? 'stop' : 'play'} size={18} />
                    <span>
                      {x.name}
                      <small>
                        {(x.end - x.start).toFixed(1)} s{s.hotkeys.map[`sound:${x.id}`] && `, ${s.hotkeys.map[`sound:${x.id}`]}`}
                      </small>
                    </span>
                    <span className="sr">{on ? 'Stop' : 'Play'}</span>
                  </button>
                  <IconButton icon="settings" size={16} label={`Edit ${x.name}`} pressed={x.id === picked} onClick={() => setPicked(x.id === picked ? null : x.id)} />
                </li>
              );
            })}
          </ul>
        ) : (
          <Empty>
            {q
              ? `Nothing matches “${query.trim()}”.`
              : sounds.length
                ? 'This collection is empty.'
                : 'Voxform comes without sounds. Add your own WAV, MP3, FLAC, OGG, AIFF or M4A files; they are copied and never leave this computer.'}
          </Empty>
        )}
        {!audible && sounds.length > 0 && <p className="note">Sounds play once Voxform is on and a route or “Hear yourself” is active.</p>}
      </section>
      {chosen && <Editor key={chosen.id} sound={chosen} playing={playing.includes(chosen.id)} onGone={() => setPicked(null)} />}
      <Dialog
        title={naming?.id === null ? 'New collection' : 'Rename collection'}
        open={naming !== null}
        onClose={() => setNaming(null)}
        actions={
          <>
            <Button onClick={() => setNaming(null)}>Cancel</Button>
            <Button tone="primary" disabled={!naming?.name.trim()} onClick={saveName}>
              Save
            </Button>
          </>
        }
      >
        <label className="field">
          Name
          <input autoFocus maxLength={60} value={naming?.name ?? ''} onChange={(e) => setNaming({ ...naming!, name: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && saveName()} />
        </label>
      </Dialog>
    </div>
  );
}

function Editor({ sound, playing, onGone }: { sound: Sound; playing: boolean; onGone: () => void }) {
  const { sounds, collections } = useApp((a) => a.board);
  const [x, set] = useLive<Sound>(sound, (v) => call('update_sound', { sound: v }));
  const [name, setName] = useState(sound.name);
  const [tags, setTags] = useState(sound.tags.join(', '));
  const put = (part: Partial<Sound>) => set({ ...x, ...part });
  const move = (d: number) => {
    const ids = sounds.map((y) => y.id);
    const i = ids.indexOf(x.id);
    if (!ids[i + d]) return;
    [ids[i], ids[i + d]] = [ids[i + d], ids[i]];
    void call('reorder_sounds', { ids });
  };
  return (
    <aside aria-label={`Edit ${sound.name}`}>
      <header className="bar">
        <h2>Edit sound</h2>
        <IconButton icon="close" label="Close" onClick={onGone} />
      </header>
      <label className="field">
        Name
        <input maxLength={60} value={name} onChange={(e) => setName(e.target.value)} onBlur={() => put({ name })} />
      </label>
      <Trim sound={x} onChange={(start, end) => put({ start, end })} />
      <Slider label="Volume" value={x.volume} min={0} max={1.5} reset={1} format={percent} onChange={(volume) => put({ volume })} />
      <div className="row stacked" role="group" aria-label="Who hears it">
        <span>
          Who hears it
          <small>{ROUTES[x.route]}</small>
        </span>
        <Segmented
          label="Who hears it"
          value={x.route}
          onChange={(route) => put({ route })}
          options={[
            { value: 'direct', label: 'Everyone' },
            { value: 'voice', label: 'With voice' },
            { value: 'monitor', label: 'Only me' },
          ]}
        />
      </div>
      <div className="row stacked">
        <span>Shortcut</span>
        <Shortcut action={`sound:${x.id}`} label={x.name} />
      </div>
      <label className="field">
        Tags, separated by commas
        <input value={tags} onChange={(e) => setTags(e.target.value)} onBlur={() => put({ tags: tags.split(',') })} />
      </label>
      <label className="field">
        Collection
        <select value={x.collection ?? ''} onChange={(e) => put({ collection: e.target.value ? Number(e.target.value) : null })}>
          <option value="">None</option>
          {collections.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
      </label>
      <label className="check">
        <input type="checkbox" checked={x.favourite} onChange={(e) => put({ favourite: e.target.checked })} />
        Favourite
      </label>
      <div className="inline">
        <IconButton icon="left" label="Move earlier" onClick={() => move(-1)} />
        <IconButton icon="right" label="Move later" onClick={() => move(1)} />
        <Button icon={playing ? 'stop' : 'play'} onClick={() => call(playing ? 'stop_sound' : 'play_sound', { id: x.id })}>
          {playing ? 'Stop' : 'Play'}
        </Button>
        <Button tone="danger" icon="trash" onClick={() => call('delete_sound', { id: x.id }).then(onGone)}>
          Remove
        </Button>
      </div>
      <p className="fine">Removing deletes Voxform’s copy. Your original file is not touched.</p>
    </aside>
  );
}

function Trim({ sound, onChange }: { sound: Sound; onChange: (start: number, end: number) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const { start, end, seconds, overview } = sound;
  const pct = (t: number) => (seconds ? (t / seconds) * 100 : 0);
  const at = (e: PointerEvent) => {
    const r = box.current!.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * seconds;
  };
  const set = (which: 'start' | 'end', t: number) =>
    which === 'start' ? onChange(Math.min(Math.max(0, t), end - 0.05), end) : onChange(start, Math.max(Math.min(seconds, t), start + 0.05));
  const handle = (which: 'start' | 'end', v: number) => (
    <span
      role="slider"
      tabIndex={0}
      aria-label={which === 'start' ? 'Start' : 'End'}
      aria-valuemin={0}
      aria-valuemax={Number(seconds.toFixed(2))}
      aria-valuenow={Number(v.toFixed(2))}
      aria-valuetext={`${v.toFixed(2)} seconds`}
      className={`trim-handle ${which}`}
      style={{ left: `${pct(v)}%` }}
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={(e) => e.buttons & 1 && set(which, at(e))}
      onKeyDown={(e) => {
        const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
        if (!d) return;
        e.preventDefault();
        set(which, v + d * (e.shiftKey ? 0.25 : 0.02));
      }}
    />
  );
  return (
    <div className="trim">
      <div className="slider-head">
        <span>Trim</span>
        <output>
          {start.toFixed(2)} to {end.toFixed(2)} s
        </output>
      </div>
      <div className="trim-box" ref={box}>
        <svg viewBox={`0 0 ${overview.length || 1} 100`} preserveAspectRatio="none" aria-hidden="true">
          <path d={overview.map((p, i) => `M${i + 0.5} ${50 - Math.max(1, p / 2)}V${50 + Math.max(1, p / 2)}`).join('')} stroke="currentColor" strokeWidth={1.2} vectorEffect="non-scaling-stroke" />
        </svg>
        <span className="cut" style={{ left: 0, width: `${pct(start)}%` }} />
        <span className="cut" style={{ right: 0, width: `${100 - pct(end)}%` }} />
        {handle('start', start)}
        {handle('end', end)}
      </div>
    </div>
  );
}
